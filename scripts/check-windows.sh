#!/bin/sh
# Compiles the Windows code on a Mac, without linking or running it. The TLS library holds
# C code, which needs Microsoft's headers to compile. `cargo clippy` never uses the result, so a
# stand-in compiler writes empty files instead. Arguments go to cargo, as `--features noctur-app/release`.
set -eu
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
CC_x86_64_pc_windows_msvc="$tools/cc" AR_x86_64_pc_windows_msvc="$tools/cc" \
  cargo clippy --workspace --all-targets --target x86_64-pc-windows-msvc "$@" -- -D warnings
