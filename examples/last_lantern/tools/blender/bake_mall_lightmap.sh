#!/bin/sh
set -eu
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT HUP INT TERM
"${PYTHON:-python3}" "$here/bake_mall_lightmap.py" prepare "$work"
"${BLENDER:-blender}" -b --python-exit-code 1 --python "$here/bake_mall_cycles.py" -- "$work"
"${PYTHON:-python3}" "$here/bake_mall_lightmap.py" pack "$work"
