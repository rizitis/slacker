#!/bin/bash

if [ "$EUID" -eq 0 ]; then
  echo "Είσαι Μαλάκας: Αυτό το script δεν πρέπει να εκτελείται ως root." >&2
  exit 1
fi

CWD="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(dirname "$CWD")"

CLI_SRC="$ROOT/slacker-cli"
GUI_SRC="$ROOT/slacker-gui"
FLATPAK_SRC="$ROOT/slacker-flatpak"

FILES="README.md NEWS LICENSE TODO slack-desc doinst.sh slacker.SlackBuild slacker-banner.svg slacker.nfo CONTRIBUTORS"
DONT="containers target vendor ps4-controler-test slacker.SlackBuild"

PRGNAM=slacker
VERSION3=$(awk -F'"' '/^version/ {print $2; exit}' "$CLI_SRC/Cargo.toml")
VERSION2=$(awk -F'"' '/^version/ {print $2; exit}' "$FLATPAK_SRC/Cargo.toml")
VERSION=$(awk -F'"' '/^version/ {print $2; exit}' "$GUI_SRC/Cargo.toml")

DIRNAME="$PRGNAM-gui-$VERSION-source" # (gui)
DIRNAME2="$PRGNAM-flatpak-$VERSION2-source" # (flatpak)
DIRNAME3="$PRGNAM-cli-$VERSION3-source" # (cli)
OUTPUT="/tmp/$DIRNAME"
OUTPUT2="/tmp/$DIRNAME2"
OUTPUT3="/tmp/$DIRNAME3"
T=$(date)

# Καθαρισμός αν υπάρχει ήδη
rm -rf "$OUTPUT" "$OUTPUT2" "$OUTPUT3" || exit 1
mkdir -p "$OUTPUT" "$OUTPUT2" "$OUTPUT3" || exit 1

# Αντιγραφή πηγαίου κώδικα
#cp -R "$CLI_SRC" "$GUI_SRC" "$FLATPAK_SRC" "$OUTPUT/"

# Αντιγραφή πηγαίου κώδικα FLATPAK
cp -R "$FLATPAK_SRC" "$OUTPUT2/"
cat $CWD/slacker-flatpak.SlackBuild > "$OUTPUT2/"slacker-flatpak.SlackBuild
echo "flatpak" > "$OUTPUT2/"slack-required

# Αντιγραφή λοιπών αρχείων από το ROOT
(cd "$ROOT" && cp -R $FILES "$OUTPUT/")
(cd "$ROOT" && cp -R $FILES "$OUTPUT2/")
(cd "$ROOT" && cp -R $FILES "$OUTPUT3/")

# Αφαίρεση ανεπιθύμητων φακέλων/αρχείων
for item in $DONT; do
    find "$OUTPUT2" -name "$item" -exec rm -rf {} +
done
cat $CWD/slacker-flatpak-slack-desc > "$OUTPUT2/"slack-desc
# Make one more copy for slacker-flatpak
tar --owner=0 --group=0 -cvzf "/tmp/$DIRNAME2.tar.gz" -C /tmp "$DIRNAME2"
md5sum "/tmp/$DIRNAME2.tar.gz" > "/tmp/$DIRNAME2.md5"
minisign -Sm "/tmp/$DIRNAME2.tar.gz" -t "r-tz: $T"
minisign -Sm "/tmp/$DIRNAME2.md5" -t "r-tz: $T"

# Αφαίρεση flatpak
#find "$OUTPUT" -name "slacker-flatpak" -exec rm -rf {} +
#rm "$OUTPUT/"slacker-flatpak.SlackBuild

cat $CWD/slacker-gui-slack-desc > "$OUTPUT/"slack-desc
# Αντιγραφή slacker (gui) tarball & MD5
cp -R "$GUI_SRC" "$OUTPUT/"

# Αφαίρεση ανεπιθύμητων φακέλων/αρχείων (μετά την αντιγραφή του source)
for item in $DONT; do
    find "$OUTPUT" -name "$item" -exec rm -rf {} +
done
cat $CWD/slacker-gui.SlackBuild > "$OUTPUT/"slacker-gui.SlackBuild
echo "slacker" > "$OUTPUT/"slack-conflicts
echo "slacker-cli" > "$OUTPUT/"slack-required

# Δημιουργία slacker (gui) tarball & MD5
tar --owner=0 --group=0 -cvzf "/tmp/$DIRNAME.tar.gz" -C /tmp "$DIRNAME"
md5sum "/tmp/$DIRNAME.tar.gz" > "/tmp/$DIRNAME.md5"
minisign -Sm "/tmp/$DIRNAME.tar.gz" -t "r-tz: $T"
minisign -Sm "/tmp/$DIRNAME.md5" -t "r-tz: $T"

# Αφαίρεση gui
#find "$OUTPUT" -name "slacker-gui" -exec rm -rf {} +
#rm "$OUTPUT/"slacker-gui.SlackBuild

cat $CWD/slacker-cli-slack-desc > "$OUTPUT3/"slack-desc
# Αντιγραφή πηγαίου κώδικα slacker-cli
cp -R "$CLI_SRC" "$OUTPUT3/"

# Αφαίρεση ανεπιθύμητων φακέλων/αρχείων (μετά την αντιγραφή του source)
for item in $DONT; do
    find "$OUTPUT3" -name "$item" -exec rm -rf {} +
done
cat $CWD/slacker-cli.SlackBuild > "$OUTPUT3/"slacker-cli.SlackBuild
echo "slacker" > "$OUTPUT3/"slack-conflicts


# Make one more copy for slacker-cli (no gui)
tar --owner=0 --group=0 -cvzf "/tmp/$DIRNAME3.tar.gz" -C /tmp "$DIRNAME3"
md5sum "/tmp/$DIRNAME3.tar.gz" > "/tmp/$DIRNAME3.md5"
minisign -Sm "/tmp/$DIRNAME3.tar.gz" -t "r-tz: $T"
minisign -Sm "/tmp/$DIRNAME3.md5" -t "r-tz: $T"

# Καθαρισμός προσωρινού φακέλου
rm -rf "$OUTPUT" "$OUTPUT2" "$OUTPUT3" || exit 1

echo ""
echo "Done: /tmp/$DIRNAME.tar.gz and MD5"
echo "Done: /tmp/$DIRNAME2.tar.gz and MD5"
echo "Done: /tmp/$DIRNAME3.tar.gz and MD5"
echo ""
