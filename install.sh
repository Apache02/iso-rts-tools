#!/bin/sh
# Installs the viewers and thumbnailers a GitHub release has, for the current user.
#
#   curl -fsSL https://raw.githubusercontent.com/Apache02/iso-rts-tools/main/install.sh | sh
#
# VERSION=v0.1.0 picks a release; without it the newest one is installed.

set -eu

REPO=Apache02/iso-rts-tools
ARCHIVE=iso-rts-tools-linux-x86_64.tar.gz
PROGRAMS="vxl-view shp-view map-view vxl-thumb shp-thumb"

fail() {
    echo "install.sh: $*" >&2
    exit 1
}

# The newest release, pre-releases included: GitHub's "latest" link leaves those out.
newest_version() {
    curl -fsSL "https://api.github.com/repos/$REPO/releases?per_page=1" |
        sed -n 's/.*"tag_name": *"\([^"]*\)".*/\1/p' | head -n 1
}

# Everything runs from here, so that a download cut short runs nothing.
main() {
    [ "$(uname -s) $(uname -m)" = "Linux x86_64" ] ||
        fail "there are builds for Linux on x86_64 only; see https://github.com/$REPO"
    for tool in curl tar gzip install; do
        command -v "$tool" >/dev/null || fail "$tool is needed"
    done

    version=${VERSION:-$(newest_version)}
    [ -n "$version" ] || fail "found no release of $REPO"

    bin=$HOME/.local/bin
    share=${XDG_DATA_HOME:-$HOME/.local/share}
    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT
    trap 'exit 1' HUP INT TERM

    echo "Downloading $REPO $version"
    curl -fsSL -o "$tmp/$ARCHIVE" \
        "https://github.com/$REPO/releases/download/$version/$ARCHIVE" ||
        fail "failed to download $ARCHIVE of $version"
    mkdir "$tmp/files"
    tar -xzf "$tmp/$ARCHIVE" -C "$tmp/files"

    # Older releases lack the programs added since.
    programs=
    for program in $PROGRAMS; do
        if [ -f "$tmp/files/$program" ]; then
            programs="${programs:+$programs }$program"
        else
            echo "$version has no $program"
        fi
    done
    [ -n "$programs" ] || fail "$ARCHIVE of $version has no programs"

    # Before anything is replaced: a system older than the build cannot run it.
    for program in $programs; do
        "$tmp/files/$program" --version >/dev/null ||
            fail "$program does not run on this system; nothing was installed"
    done

    for program in $programs; do
        install -Dm755 "$tmp/files/$program" "$bin/$program"
        # The thumbnailers have files for the file manager too.
        [ -d "$tmp/files/apps/$program/share" ] || continue
        for file in "$tmp/files/apps/$program/share"/*/*.thumbnailer; do
            install -Dm644 "$file" "$share/thumbnailers/${file##*/}"
        done
        for file in "$tmp/files/apps/$program/share"/mime/packages/*.xml; do
            install -Dm644 "$file" "$share/mime/packages/${file##*/}"
        done
    done
    if command -v update-mime-database >/dev/null; then
        update-mime-database "$share/mime"
    else
        echo "update-mime-database is missing: thumbnails need the shared-mime-info package"
    fi
    # File managers do not retry files whose thumbnails failed before.
    rm -rf "${XDG_CACHE_HOME:-$HOME/.cache}/thumbnails/fail"

    echo "Installed in $bin: $programs"
    case ":$PATH:" in
        *":$bin:"*) ;;
        *) echo "$bin is not on your PATH: add it, or log out and in again" ;;
    esac
    echo "Restart the file manager to see thumbnails (for Nemo: nemo -q)"
}

main
