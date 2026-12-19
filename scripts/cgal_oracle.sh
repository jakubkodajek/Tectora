#!/usr/bin/env bash
# Builds the CGAL test oracle for crates/tectora-roof/tests/cgal_oracle.rs
# and prints its path:
#
#   export TECTORA_CGAL_ORACLE="$(scripts/cgal_oracle.sh)"
#   cargo test -p tectora-roof --test cgal_oracle -- --nocapture
#
# Needs g++, curl and the Boost, GMP and MPFR headers (Debian/Ubuntu:
# libboost-dev libgmp-dev libmpfr-dev; macOS: brew install boost gmp mpfr).
# CGAL itself is header-only and is downloaded into target/cgal.
#
# CGAL's straight skeleton is GPL. The oracle is a development tool: it is
# never linked into, bundled with or shipped beside Tectora (ADR-0013).
set -euo pipefail

VERSION=6.2.1
root="$(cd "$(dirname "$0")/.." && pwd)"
dir="$root/target/cgal"
mkdir -p "$dir"
if [ ! -d "$dir/CGAL-$VERSION/include/CGAL" ]; then
  curl -fsSL -o "$dir/cgal.tar.xz" \
    "https://github.com/CGAL/cgal/releases/download/v$VERSION/CGAL-$VERSION-library.tar.xz"
  tar -xf "$dir/cgal.tar.xz" -C "$dir"
fi
flags=()
if command -v brew >/dev/null 2>&1; then
  prefix="$(brew --prefix)"
  flags=(-I"$prefix/include" -L"$prefix/lib")
fi
g++ -O1 -std=c++17 -I"$dir/CGAL-$VERSION/include" "${flags[@]}" \
  "$root/scripts/cgal-oracle/oracle.cpp" -o "$dir/oracle" -lgmp -lmpfr
echo "$dir/oracle"
