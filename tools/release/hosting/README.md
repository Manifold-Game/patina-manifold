# Hosting Patina's releases

Releases are served at `https://docs.manifold.quest/patina/<version>/` (the owner's call, Q2),
from the same host and Caddy site as the modding docs. Nothing has been published yet.

| Step | Script | Network |
|---|---|---|
| Build each platform's archive | `../build.sh --vsix <file>` (Linux), `../build.ps1 -Vsix <file>` (Windows) | none |
| Lay out `patina/<version>/` and the patina folder, and sign `SHA256SUMS` | `../stage-site.sh --version <v> <archive>...` | none |
| Check a staged release | `../verify.sh <site>/patina` (the patina folder and the version `latest.txt` names) | none |
| Upload it | `../publish.sh --version <v>` (dry run); `--apply` with `PATINA_PUBLISH_APPROVED=<v>` | `ssh`/`rsync` to the docs host |

On the host, `/srv/patina-releases/` is the patina folder:

```
/srv/patina-releases/
  <version>/                one release, never replaced (cached for a year)
  install.sh, install.ps1   the newest release's install scripts: the one-line installs
                            (`curl -fsSL …/patina/install.sh | sh`, `irm …/patina/install.ps1 | iex`)
  release-key.pub           the release key's public half, as each release holds it
  latest.txt                the newest version, written last by publish.sh
```

The four root files change with each release, so they are served with `Cache-Control:
no-cache`; the install scripts (and `.pub`, `.txt`) as `text/plain; charset=utf-8`, which
`irm … | iex` reads as a script.

`manifold-docs.patina.caddy` is the route the docs site's Caddy file (the engine's
`deploy/docs/manifold-docs.caddy`) needs before the first upload: its lines go inside the
`docs.manifold.quest { … }` block, after `redir /next /next/ 308` and before
`handle_path /next/* { … }`. Once a docs deploy has installed it, check it with
`curl -sI https://docs.manifold.quest/patina/install.ps1` (a 404 before the first upload,
then `200` with `Content-Type: text/plain; charset=utf-8`).
