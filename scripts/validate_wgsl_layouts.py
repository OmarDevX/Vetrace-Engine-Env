#!/usr/bin/env python3
"""Validate Rust/WGSL GPU layout contracts that are easy to drift.

This intentionally uses only the Python standard library so it can run even in
minimal CI environments where Rust graphics system packages are unavailable.
"""
from __future__ import annotations

import sys

from validate_environment_cubemap import main as validate_environment_cubemap


def main() -> int:
    # The active renderer owns its own Rust/WGSL ABI and bind-group routing.
    validate_environment_cubemap()
    print("WGSL layout validation passed")
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except AssertionError as exc:
        print(exc, file=sys.stderr)
        raise SystemExit(1)
