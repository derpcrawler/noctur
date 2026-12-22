#!/bin/sh
# Compiles the code for another system on a Mac, without linking or running it, such as:
#   check-target.sh x86_64-pc-windows-msvc --features noctur-app/release
# The TLS library holds C code, which needs the other system's headers to compile. `cargo clippy` never
# uses the result, so a stand-in compiler writes empty files instead. Further arguments go to cargo.
set -eu
target=$1
shift
cd "$(dirname "$0")/.."
tools=$(mktemp -d)
trap 'rm -rf "$tools"' EXIT
cat > "$tools/cc" <<'CC'
#!/bin/sh
previous=
for arg in "$@"; do
  case $arg in
    -Fo*) : > "${arg#-Fo}" ;;
    -out:*|/out:*|/OUT:*) : > "${arg#*:}" ;;
  esac
  if [ "$previous" = "-o" ]; then : > "$arg"; fi
  previous=$arg
done
CC
chmod +x "$tools/cc"
name=$(echo "$target" | tr - _)
env "CC_$name=$tools/cc" "AR_$name=$tools/cc" \
  cargo clippy --workspace --all-targets --target "$target" "$@" -- -D warnings
