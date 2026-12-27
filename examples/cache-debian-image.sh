#!/bin/sh
# Build the Debian image that ognibuild uses for its unshare sessions, from
# another mirror or with other mmdebstrap options (see README.md).
#
# Usage: cache-debian-image.sh SUITE [MIRROR [MMDEBSTRAP-OPTION...]]
set -e

if [ $# -lt 1 ]; then
    echo "Usage: $0 SUITE [MIRROR [MMDEBSTRAP-OPTION...]]" >&2
    exit 1
fi

suite=$1
mirror=${2:-http://deb.debian.org/debian}
shift
if [ $# -gt 0 ]; then shift; fi

arch=$(dpkg --print-architecture)
images=${XDG_CACHE_HOME:-$HOME/.cache}/ognibuild/images
image=$images/debian-$suite-$arch.tar.gz

mkdir -p "$images"
trap 'rm -f "$image.new.tar.gz"' EXIT

# apt-file, the Sources index and an empty /dev, as `ogni cache-env` makes them.
# shellcheck disable=SC2016 # "$1" is for mmdebstrap's hook, not this shell
mmdebstrap --mode=unshare --variant=minbase --include=apt-file \
    --customize-hook='chroot "$1" apt-file update' \
    --skip=cleanup/apt/lists --skip=output/dev \
    "$@" \
    "$suite" "$image.new.tar.gz" \
    "deb $mirror $suite main" "deb-src $mirror $suite main"

mv "$image.new.tar.gz" "$image"
echo "Saved $image"
