mod app

# List the recipes.
default:
    @just --list --unsorted

# Run the gates, then install Jam Board, both servers and jb.
install: app::install

# Run the gates, then install Jam Board and jb.
install-board: app::install-board

# Run the gates, then install jam-factory-mcp and restart the server agent.
install-mcp: app::install-mcp

# Run the gates, then install jam-factory-server and reload the server agent.
install-server: app::install-server

# Bump the version (patch, minor, major or X.Y.Z), commit and tag it as vX.Y.Z, then install.
release BUMP="patch": (app::release BUMP)
