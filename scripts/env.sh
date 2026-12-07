# Shared by the hooks and check.sh: find cargo and keep one build cache.
[ -d /opt/homebrew/opt/rustup/bin ] && PATH="/opt/homebrew/opt/rustup/bin:$PATH"
[ -d "$HOME/.cargo/bin" ] && PATH="$HOME/.cargo/bin:$PATH"
export PATH
root=$(git rev-parse --show-toplevel)

# Copies exactly what is staged to a scratch tree, so unstaged edits cannot make a commit pass.
enter_staged_snapshot() {
    snapshot="$root/target/staged"
    rm -rf "$snapshot"
    mkdir -p "$snapshot"
    git checkout-index --all --prefix="$snapshot/"
    export CARGO_TARGET_DIR="$root/target/hooks"
    cd "$snapshot"
    unset GIT_DIR GIT_INDEX_FILE GIT_WORK_TREE
}
