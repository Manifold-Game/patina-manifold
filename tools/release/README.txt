Patina @VERSION@ for @TARGET@
=============================

Patina is the language Manifold mods are written in. This folder is its creator
toolchain: everything needed to check, build, format, edit and publish a mod.

  bin/patina      the command you type: it runs each project's host program (for a
                  mod, patina-manifold beside it), and formats scripts (patina fmt)
  bin/patina-manifold  Manifold's host program: the compiler and the language server
                  (patina lsp, for an editor), which patina runs for a mod
  bin/cargo-mod   Manifold's packer, which patina publish runs (you never run it yourself)
  sdk/@TRACK@/       the Manifold SDK @TRACK@ host bundle mods are checked against (engine @ENGINE@)
  editors/patina.vsix  the VS Code extension (Cursor and VSCodium take it too), which the
                  install adds to each of those editors it finds

Install: run ./install.sh (Linux) or install.ps1 (Windows). It checks every file against
MANIFEST.sha256 first. Pass --no-editor (-NoEditor) to leave the editor extension out, and
--uninstall (-Uninstall) to remove it all again (your host links, patina hosts link, stay).
Then:

  patina --version             what is installed, and the hosts patina finds
  patina check <mod folder>    check a mod against its SDK ([package] sdk in mod.toml)
  patina build <mod folder>    build its component for a development session
                               (inside the mod's folder, the folder can be left out)
  patina fmt [--check] <paths> format scripts
  patina publish <mod folder>  build it to ship and pack <id>.mod

No engine checkout, cargo, Node or jco is needed. Publishing still runs the packer's
browser parity gate, which needs Node and Chromium until it can run elsewhere.

Built from patina @COMMIT@.
