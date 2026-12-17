# install.ps1: install Patina's creator toolchain (patina.exe and patina-manifold.exe, its SDK
# and packer, and the VS Code extension) on Windows from a release. patina.exe is the
# front-end a person types: it runs each project's host program, and finds Manifold's,
# patina-manifold.exe, beside itself.
#
#   irm https://docs.manifold.quest/patina/install.ps1 | iex             the latest release
#   & ([scriptblock]::Create((irm https://docs.manifold.quest/patina/install.ps1))) <options>
#   powershell -ExecutionPolicy Bypass -File install.ps1 -From <where>
#        a release: the patina folder (its latest.txt names the newest version) or one
#        version's folder, as a URL or a folder path
#   powershell -ExecutionPolicy Bypass -File install.ps1 -Archive <patina-....zip>
#   powershell -ExecutionPolicy Bypass -File install.ps1
#        inside an unpacked release: that release; anywhere else: the latest
#   options: [-Prefix <dir>] [-NoPath] [-NoEditor] [-Unsigned] [-Uninstall]
#
# - A release is signed: SHA256SUMS.sig is an `ssh-keygen -Y` signature of SHA256SUMS by the
#   release key, whose public half is $ReleaseKey below. With -From (or no arguments, outside
#   a release) or -Archive, the script checks that signature (ssh-keygen.exe, Windows' OpenSSH
#   client), then the archive against its digest in SHA256SUMS, then every file of the release
#   against its MANIFEST.sha256, before it installs anything. -Unsigned installs an archive
#   with no signature (a local build): its files are still checked against SHA256SUMS, when
#   there is one, and the manifest.
# - -From fetches latest.txt (from a patina folder), SHA256SUMS, its signature and the Windows
#   archive, and nothing else. latest.txt is not signed: the version it names must be the
#   signed archive's.
# - Inside an unpacked release there is no signature to check: the files are checked against
#   the manifest only.
# - It installs the release to <Prefix>\<version> (default %LOCALAPPDATA%\Programs\Patina),
#   points the junction <Prefix>\current at it, and puts <Prefix>\current\bin on the user's
#   PATH (unless -NoPath): both programs are in that bin. The release's patina-manifold.exe
#   finds its SDK and packer beside itself.
# - The release's editors\patina.vsix is added to each of VS Code, Cursor and VSCodium that is
#   found (on the PATH or in its usual install folder), with `<editor> --install-extension`,
#   unless -NoEditor. PATINA_EDITOR_CMD names the one editor command to use instead of looking.
# - -Uninstall removes the junction, every installed version (both programs), the PATH entry,
#   and the editor extension from the editors this script added it to (unless -NoEditor). It
#   leaves the user's own host links (`patina hosts link`, in %APPDATA%\patina\hosts.toml)
#   alone.
# - PATINA_RELEASES replaces https://docs.manifold.quest/patina/ (where releases live).
#
# Piped into iex it runs in the caller's session: everything is one function, called on the
# last lines, which never closes the window (a failure is said, not `exit`ed, there).
param(
    [string]$Prefix = (Join-Path $env:LOCALAPPDATA 'Programs\Patina'),
    [string]$Archive = '',
    [string]$From = '',
    [switch]$NoPath,
    [switch]$NoEditor,
    [switch]$Unsigned,
    [switch]$Uninstall
)

function Invoke-PatinaInstall([string]$Prefix, [string]$Archive, [string]$From, [bool]$NoPath,
    [bool]$NoEditor, [bool]$Unsigned, [bool]$Uninstall, [string]$Here) {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'

    # The release key's public half (tools/release/release-key.pub; install.sh holds the same).
    $ReleaseKey = 'ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIBrcXcMrs98GFVe5oflveJF6vwzMxoDRQiVfHmwD2rKF'
    # Where releases live: latest.txt names the newest, <version>/ holds each.
    $Latest = if ($env:PATINA_RELEASES) { $env:PATINA_RELEASES } else { 'https://docs.manifold.quest/patina/' }
    $ExtensionId = 'manifoldgames.patina'
    # The programs a release holds, side by side in bin\: the front-end and Manifold's host.
    $Programs = @('patina.exe', 'patina-manifold.exe')
    $Target = 'x86_64-pc-windows-msvc'

    function Say([string]$m) { Write-Host "install.ps1: $m" }
    function Die([string]$m) { throw [System.InvalidOperationException]::new($m) }

    $current = Join-Path $Prefix 'current'
    $bin = Join-Path $current 'bin'
    $record = Join-Path $Prefix 'editors.txt'

    function Set-UserPath([bool]$add) {
        $path = [Environment]::GetEnvironmentVariable('Path', 'User')
        if ($null -eq $path) { $path = '' }
        $parts = @($path.Split(';') | Where-Object { $_ -ne '' -and $_ -ne $bin })
        if ($add) { $parts += $bin }
        [Environment]::SetEnvironmentVariable('Path', ($parts -join ';'), 'User')
    }

    # Run an editor command; its output is dropped. Returns its exit code.
    function Invoke-Editor([string]$cmd, [string[]]$arguments) {
        $saved = $ErrorActionPreference
        $ErrorActionPreference = 'Continue'
        try { & $cmd @arguments 2>&1 | Out-Null; $code = $LASTEXITCODE } catch { $code = 1 }
        $ErrorActionPreference = $saved
        if ($null -eq $code) { $code = 0 }
        return $code
    }

    # The editor commands to add the extension with: PATINA_EDITOR_CMD, or each of VS Code,
    # Cursor and VSCodium on the PATH or in its usual install folder.
    function Get-EditorCommands {
        if ($env:PATINA_EDITOR_CMD) { return @($env:PATINA_EDITOR_CMD) }
        $found = @()
        $editors = @(
            @('code', "$env:LOCALAPPDATA\Programs\Microsoft VS Code\bin\code.cmd", "$env:ProgramFiles\Microsoft VS Code\bin\code.cmd"),
            @('cursor', "$env:LOCALAPPDATA\Programs\cursor\resources\app\bin\cursor.cmd"),
            @('codium', "$env:LOCALAPPDATA\Programs\VSCodium\bin\codium.cmd", "$env:ProgramFiles\VSCodium\bin\codium.cmd")
        )
        foreach ($e in $editors) {
            $cmd = Get-Command "$($e[0]).cmd" -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
            if ($null -ne $cmd) { $found += $cmd.Source; continue }
            $at = @($e[1..($e.Count - 1)] | Where-Object { Test-Path $_ -PathType Leaf }) | Select-Object -First 1
            if ($null -ne $at) { $found += $at }
        }
        return $found
    }

    # Add the install's editors\patina.vsix to each editor found. An editor it adds it to,
    # that didn't have it before, is written to <Prefix>\editors.txt, for -Uninstall.
    function Add-EditorExtension([string]$dest) {
        $vsix = Join-Path $dest 'editors\patina.vsix'
        if (-not (Test-Path $vsix -PathType Leaf)) { Say "this release has no editor extension (editors\patina.vsix)"; return }
        if ($NoEditor) { Say "left the editor extension out (-NoEditor): $vsix"; return }
        $recorded = @()
        if (Test-Path $record) { $recorded = @(Get-Content $record) }
        $added = $false
        foreach ($cmd in Get-EditorCommands) {
            $saved = $ErrorActionPreference
            $ErrorActionPreference = 'Continue'
            $had = $false
            try { $had = [bool](@(& $cmd --list-extensions 2>$null) | Where-Object { $_.Trim() -eq $ExtensionId }) } catch { }
            $ErrorActionPreference = $saved
            if ((Invoke-Editor $cmd @('--install-extension', $vsix, '--force')) -eq 0) {
                Say "added the Patina extension to $(Split-Path -Leaf $cmd)"
                $added = $true
                if (-not $had -and $recorded -notcontains $cmd) {
                    $recorded += $cmd
                    [IO.File]::WriteAllText($record, (($recorded -join "`r`n") + "`r`n"))
                }
            } else {
                Say "couldn't add the Patina extension to ${cmd}: run `"$cmd`" --install-extension `"$vsix`""
            }
        }
        if (-not $added) { Say "no VS Code, Cursor or VSCodium found: to add the Patina extension later, run <editor> --install-extension `"$vsix`"" }
    }

    if ($Uninstall) {
        if (Test-Path $record) {
            if ($NoEditor) {
                Say "left the Patina extension in your editors (-NoEditor)"
            } else {
                foreach ($cmd in Get-Content $record) {
                    if ($cmd.Trim() -eq '') { continue }
                    if ((Test-Path $cmd -PathType Leaf) -and (Invoke-Editor $cmd @('--uninstall-extension', $ExtensionId)) -eq 0) {
                        Say "removed the Patina extension from $(Split-Path -Leaf $cmd)"
                    } else {
                        Say "couldn't remove the Patina extension from ${cmd}: run `"$cmd`" --uninstall-extension $ExtensionId"
                    }
                }
            }
        }
        if (Test-Path $current) { cmd /c rmdir "$current" | Out-Null }
        if (Test-Path $Prefix) { Remove-Item -Recurse -Force $Prefix }
        if (-not $NoPath) { Set-UserPath $false }
        Say "removed $Prefix"
        Say "left your host links (patina hosts link) as they are"
        return
    }

    if ($Archive -ne '' -and $From -ne '') { Die "give -From or -Archive, not both" }

    # PowerShell 5.1 may not offer TLS 1.2 by itself.
    try { [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12 } catch { }

    # SHA256SUMS in folder $dir, signed by the release key, or the install stops.
    function Test-Signature([string]$dir) {
        $sums = Join-Path $dir 'SHA256SUMS'
        if (-not (Test-Path "$sums.sig" -PathType Leaf)) {
            Die "no SHA256SUMS.sig beside SHA256SUMS in ${dir}: not installing an unsigned release (-Unsigned for a local build)"
        }
        $keygen = Get-Command ssh-keygen.exe -ErrorAction SilentlyContinue
        if ($null -eq $keygen) { Die "no ssh-keygen.exe (Windows' OpenSSH client) to check the release's signature with" }
        $signers = Join-Path $work 'allowed_signers'
        [IO.File]::WriteAllText($signers, "patina-release namespaces=`"patina-release`" $ReleaseKey`n", (New-Object Text.UTF8Encoding $false))
        # SHA256SUMS goes to ssh-keygen as its bytes: a PowerShell pipe would re-encode it.
        $p = Start-Process -FilePath $keygen.Source -NoNewWindow -Wait -PassThru `
            -ArgumentList @('-Y', 'verify', '-f', "`"$signers`"", '-I', 'patina-release', '-n', 'patina-release', '-s', "`"$sums.sig`"") `
            -RedirectStandardInput $sums -RedirectStandardOutput (Join-Path $work 'verify.out') -RedirectStandardError (Join-Path $work 'verify.err')
        if ($p.ExitCode -ne 0) { Die "SHA256SUMS in $dir is not signed by the release key: not installing it" }
        Say "checked SHA256SUMS's signature (the release key)"
    }

    # Fetch $name from $base (a URL or a folder) into $to; $false when it isn't there.
    function Get-ReleaseFileOrNot([string]$base, [string]$name, [string]$to) {
        if ($base -match '^(https?|file)://') {
            try { Invoke-WebRequest -UseBasicParsing -Uri ($base.TrimEnd('/') + '/' + $name) -OutFile $to; return $true } catch { return $false }
        }
        $file = Join-Path $base $name
        if (-not (Test-Path $file -PathType Leaf)) { return $false }
        Copy-Item $file $to
        return $true
    }
    function Get-ReleaseFile([string]$base, [string]$name, [string]$to) {
        if (Get-ReleaseFileOrNot $base $name $to) { return }
        if ($base -match '^(https?|file)://') { Die "couldn't fetch $($base.TrimEnd('/'))/$name" }
        Die "no $name in $base"
    }

    New-Item -ItemType Directory -Force $Prefix | Out-Null
    $work = Join-Path $Prefix (".install." + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force $work | Out-Null
    try {
        $signed = $false
        $relVersion = ''
        $inRelease = $Here -ne '' -and (Test-Path (Join-Path $Here 'VERSION')) -and (Test-Path (Join-Path $Here 'MANIFEST.sha256'))
        if ($Archive -eq '' -and $From -eq '' -and -not $inRelease) {
            $From = $Latest
            Say "installing the latest release from $From"
        }
        if ($From -ne '') {
            $fetched = Join-Path $work 'from'
            New-Item -ItemType Directory -Force $fetched | Out-Null
            # The patina folder names its latest version; a version's folder has no latest.txt.
            $rel = $From
            $latestFile = Join-Path $fetched 'latest.txt'
            if (Get-ReleaseFileOrNot $From 'latest.txt' $latestFile) {
                $relVersion = ([IO.File]::ReadAllText($latestFile) -split "`n")[0].Trim()
                if ($relVersion -notmatch '^[0-9][0-9A-Za-z.+-]*$') { Die "$($From.TrimEnd('/'))/latest.txt doesn't name a version" }
                Remove-Item $latestFile
                if ($From -match '^(https?|file)://') { $rel = $From.TrimEnd('/') + "/$relVersion/" } else { $rel = Join-Path $From $relVersion }
                Say "the latest release is $relVersion ($rel)"
            }
            Get-ReleaseFile $rel 'SHA256SUMS' (Join-Path $fetched 'SHA256SUMS')
            Get-ReleaseFile $rel 'SHA256SUMS.sig' (Join-Path $fetched 'SHA256SUMS.sig')
            Test-Signature $fetched
            $name = $null
            foreach ($line in Get-Content (Join-Path $fetched 'SHA256SUMS')) {
                $f = $line -split '\s+', 2
                if ($f.Count -eq 2) {
                    $n = $f[1].TrimStart('*')
                    if ($null -eq $name -and $n -like "patina-*-$Target.zip") { $name = $n }
                }
            }
            if ($null -eq $name) { Die "the release at $rel has no archive for $Target" }
            if ($relVersion -ne '' -and $name -ne "patina-$relVersion-$Target.zip") {
                Die "latest.txt names $relVersion, but its folder holds ${name}: not installing it"
            }
            $Archive = Join-Path $fetched $name
            Get-ReleaseFile $rel $name $Archive
            Say "fetched $name"
            $signed = $true
        } elseif ($Archive -ne '') {
            if (-not (Test-Path $Archive -PathType Leaf)) { Die "no archive at $Archive" }
            if (-not $Unsigned) {
                Test-Signature (Split-Path (Resolve-Path $Archive).Path -Parent)
                $signed = $true
            }
        }
        if ($Archive -ne '') {
            if (-not (Test-Path $Archive -PathType Leaf)) { Die "no archive at $Archive" }
            $Archive = (Resolve-Path $Archive).Path
            $base = Split-Path $Archive -Leaf
            $sums = Join-Path (Split-Path $Archive -Parent) 'SHA256SUMS'
            if (Test-Path $sums) {
                $want = $null
                foreach ($line in Get-Content $sums) {
                    $f = $line -split '\s+', 2
                    if ($f.Count -eq 2 -and ($f[1] -eq $base -or $f[1] -eq "*$base")) { $want = $f[0] }
                }
                if ($null -eq $want) { Die "$sums lists no $base" }
                $have = (Get-FileHash -Algorithm SHA256 $Archive).Hash.ToLower()
                if ($have -ne $want.ToLower()) { Die "$base doesn't match its digest in SHA256SUMS: not installing it" }
                Say "checked $base against SHA256SUMS"
            } elseif ($signed) {
                Die "no SHA256SUMS beside $base"
            } else {
                Say "no SHA256SUMS beside ${base}: checking the files inside it only"
            }
            $unpacked = Join-Path $work 'unpack'
            Expand-Archive -Path $Archive -DestinationPath $unpacked
            $folders = @(Get-ChildItem -Directory $unpacked)
            if ($folders.Count -ne 1) { Die "$base doesn't hold one release folder" }
            $src = $folders[0].FullName
        } else {
            $src = $Here
            Say "installing the unpacked release in ${src}: there is no signature to check here (-From or -Archive check it)"
        }

        $versionFile = Join-Path $src 'VERSION'
        $manifest = Join-Path $src 'MANIFEST.sha256'
        if (-not (Test-Path $versionFile)) { Die "$src is not an unpacked release (no VERSION)" }
        foreach ($p in $Programs) {
            if (-not (Test-Path (Join-Path $src "bin\$p") -PathType Leaf)) { Die "$src is not an unpacked release (no bin\$p)" }
        }
        if (-not (Test-Path $manifest)) { Die "$src has no MANIFEST.sha256 to check its files by" }
        $version = (Get-Content $versionFile -TotalCount 1).Trim()
        $bad = $false
        $count = 0
        foreach ($line in Get-Content $manifest) {
            if ($line.Trim() -eq '') { continue }
            $f = $line -split '\s+', 2
            $f[1] = $f[1] -replace '^\*', ''
            $file = Join-Path $src ($f[1] -replace '/', '\')
            $count += 1
            if (-not (Test-Path $file -PathType Leaf)) { Write-Host "install.ps1: missing $($f[1])"; $bad = $true; continue }
            $have = (Get-FileHash -Algorithm SHA256 $file).Hash.ToLower()
            if ($have -ne $f[0].ToLower()) { Write-Host "install.ps1: $($f[1]) doesn't match the manifest"; $bad = $true }
        }
        if ($bad) { Die "the release's files don't match its manifest: not installing it" }
        if ($relVersion -ne '' -and $version -ne $relVersion) {
            Die "latest.txt names $relVersion, but the release in its folder is ${version}: not installing it"
        }
        Say "checked $count files of patina $version"

        $dest = Join-Path $Prefix $version
        if (Test-Path "$dest.new") { Remove-Item -Recurse -Force "$dest.new" }
        Copy-Item -Recurse $src "$dest.new"
        if (Test-Path $current) { cmd /c rmdir "$current" | Out-Null }
        if (Test-Path $dest) { Remove-Item -Recurse -Force $dest }
        Move-Item "$dest.new" $dest
        New-Item -ItemType Junction -Path $current -Target $dest | Out-Null
        Say "installed patina $version in $dest ($current points at it)"
        if (-not $NoPath) {
            Set-UserPath $true
            Say "put $bin on your PATH (new terminals see it)"
        }
        & (Join-Path $bin 'patina.exe') --version
        if ($LASTEXITCODE -ne 0) { Die "the installed patina.exe didn't run" }
        Add-EditorExtension $dest
    } finally {
        if (Test-Path $work) { Remove-Item -Recurse -Force $work }
    }
}

# Run from a file, its folder may be an unpacked release, and a failure exits nonzero; piped
# into iex there is neither, and a failure must not close the caller's window.
$patinaFile = $PSCommandPath
$patinaHere = if ($patinaFile) { Split-Path -Parent $patinaFile } else { '' }
$patinaFailed = $null
try {
    Invoke-PatinaInstall -Prefix $Prefix -Archive $Archive -From $From -NoPath $NoPath.IsPresent `
        -NoEditor $NoEditor.IsPresent -Unsigned $Unsigned.IsPresent -Uninstall $Uninstall.IsPresent -Here $patinaHere
} catch {
    $patinaFailed = $_.Exception.Message
}
if ($null -ne $patinaFailed) {
    if ($patinaFile) {
        [Console]::Error.WriteLine("install.ps1: $patinaFailed")
        exit 1
    }
    Write-Host "install.ps1: $patinaFailed" -ForegroundColor Red
}
