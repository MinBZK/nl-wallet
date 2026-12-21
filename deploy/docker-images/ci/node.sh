#!/usr/bin/env bash
set -euxo pipefail

wget --no-hsts -q -O ./setup.sh https://deb.nodesource.com/setup_26.x
echo "4b735bb6ffba89e2965fa4219ec24c598b19d7ca63796ff6afaa324583333384  setup.sh" | sha256sum -c

chmod +x ./setup.sh
./setup.sh
rm ./setup.sh

DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    nodejs=26.15.1-1nodesource1

# Refresh npm's bundled dependencies independently of the Node.js release.
npm install --global npm@11.21.3 pnpm@12.29.0

npm --version
node --version
pnpm --version
