#!/bin/sh
# Prepare signed GUI packages in a private directory without installing them.
set -eu
directory=$(realpath "$1")
test "$(id -u)" -ne 0
test "$(stat -c %u "$directory")" = "$(id -u)"
for folder in packages runtime gpg; do
    path="$directory/$folder"
    if test -e "$path" || test -L "$path"; then
        test ! -L "$path"
        test -d "$path"
        test "$(stat -c %u "$path")" = "$(id -u)"
    else
        mkdir -m700 "$path"
    fi
done
if test ! -f "$directory/package-plan.txt"; then
    pacman -Sp --print-format '%n %f %h %g %l' tk gtk4 >"$directory/package-plan.txt"
fi
if test ! -f "$directory/gpg/archlinux.gpg"; then
    gpg --batch --dearmor --output "$directory/gpg/archlinux.gpg" /usr/share/pacman/keyrings/archlinux.gpg
fi
while read -r package filename digest signature url; do
    case "$filename" in
        */*|..*|'') exit 1 ;;
    esac
    target="$directory/packages/$filename"
    test ! -L "$target"
    test ! -L "$target.part"
    test ! -L "$target.sig"
    if ! printf '%s  %s\n' "$digest" "$target" | sha256sum -c --status; then
        if ! curl --fail --location --proto '=https' --proto-redir '=https' \
            --connect-timeout 10 --max-time 90 --retry 1 --output "$target.part" "$url"; then
            # A local pacman index may refer to a package already rotated off mirrors.
            case "$package" in *[!a-zA-Z0-9+_-]*|'') exit 1 ;; esac
            first=$(printf '%s' "$package" | cut -c1)
            curl --fail --location --proto '=https' --proto-redir '=https' \
                --connect-timeout 10 --max-time 90 --retry 1 --output "$target.part" \
                "https://archive.archlinux.org/packages/$first/$package/$filename"
        fi
        printf '%s  %s\n' "$digest" "$target.part" | sha256sum -c
        mv "$target.part" "$target"
    fi
    printf '%s  %s\n' "$digest" "$target" | sha256sum -c
    printf '%s' "$signature" | base64 -d >"$target.sig"
    gpgv --keyring "$directory/gpg/archlinux.gpg" "$target.sig" "$target"
    bsdtar -xf "$target" -C "$directory/runtime" usr
    printf 'GUI_PACKAGE_VERIFIED %s\n' "$package"
done <"$directory/package-plan.txt"
printf 'ARCH_GUI_RUNTIME_READY\n'
