# slacker-flatpak: πρόταση σχεδιασμού

Κατάσταση: **2.0.0** (Cargo.toml και Cargo.lock, 2026-12-03). **Δεν είναι πια πειραματικό**
(απόφαση r-tz, 2026-12-05). Αποφασισμένα είναι όσα γράφει η ενότητα 1 και όσα
σημειώνονται «απόφαση r-tz» στις υπόλοιπες.
Η ενότητα 9 μαζεύει τις ερωτήσεις, η 10 όσα δεν ξέρω, η 12 το Gaming.

---

## 1. Αποφασισμένα

- Ξεχωριστό πρόγραμμα (δικό του binary και παράθυρο). **Δεν θα ενωθεί ποτέ
  με τον κώδικα του slacker-gui** (απόφαση r-tz, 2026-12-05)· ούτε κουμπί από
  το ένα στο άλλο (2026-11-15). Δεν είναι πια πειραματικό (2026-12-05).
- **Πακετάρισμα (r-tz):** τρία source tarballs, `slacker-cli-*` (μόνο cli),
  `slacker-*` (cli + gui), `slacker-flatpak-*` (cli + gui + flatpak). Όλα
  φτιάχνουν το ίδιο πακέτο `slacker`, άρα αντικαθιστούν το ένα το άλλο·
  εγκαθίσταται ένα. Δεν υπάρχει πακέτο με μόνο το slacker-flatpak.
- Όνομα `slacker-flatpak`, app-id στο ίδιο στυλ (`nl.slackware.forge.rizitis.*`).
- Φάκελος `slacker-flatpak/` δίπλα στα `slacker-cli/` και `slacker-gui/`.
- Υποστηρίζει εγκαταστάσεις user και system.
- Το GUI τρέχει το `flatpak` πάντα ως χρήστης, ποτέ μέσω pkexec. Οι αλλαγές στο
  system παίρνουν δικαιώματα από τον `flatpak-system-helper` με τους κανόνες
  polkit του συστήματος. Αν ο helper λείπει, το GUI το λέει καθαρά και δεν
  καταφεύγει μόνο του σε pkexec.
- Για κάθε εφαρμογή φαίνεται σε ποια εγκατάσταση ανήκει (system ή user) και η έκδοσή της.
- Η ερώτηση `[Y/n]` του flatpak εμφανίζεται στον χρήστη και δεν παρακάμπτεται με `-y`.
- Όπου υπάρχει σύγκρουση με αποφάσεις του slacker-cli/slacker-gui, ισχύουν οι παλιές.
- Νέα εφαρμογή εγκαθίσταται από προεπιλογή στο **user**.
- Γλώσσα του GUI: αγγλικά.
- Για την ώρα μόνο `cargo build`. Το πακετάρισμα το κάνει ο r-tz στο τέλος.
- (0.2) Οι αλλαγές (update, uninstall) τρέχουν το flatpak σε pty, γιατί χωρίς
  τερματικό το flatpak απαντά μόνο του «n» σε κάθε `[Y/n]`. Το παιδί κάνει
  `setsid`, ώστε να μην μπορεί να ζητήσει κωδικό από `/dev/tty`· το GUI δεν
  χειρίζεται ποτέ κωδικούς. Νέο άμεσο crate: `libc` (ήταν ήδη στο lock).
- (0.2) Το Stop υπάρχει πάντα (και το X/Escape οδηγούν σε αυτό). Πριν από
  κάποιο yes απαντά «n» ή τερματίζει· μετά από yes ρωτάει και τερματίζει την
  ομάδα διεργασιών του flatpak. Ο root helper δεν σταματιέται· το παράθυρο το
  λέει και δείχνει `flatpak repair`.
- (0.3) Search με `flatpak search` (τοπικά δεδομένα appstream, χωρίς δίκτυο)·
  Install με επιλογή εγκατάστασης (προεπιλογή user) και τα δικαιώματα από το
  `flatpak remote-info --show-metadata` ως πληροφορία πριν την εγκατάσταση.
- (0.4) Τα crates δεν μετράνε, μετράει να γίνει σωστό και όμορφο: `quick-xml`
  για το appstream.xml, `flate2` για το .gz όταν λείπει το ασυμπίεστο.
- (0.4) Τα εικονίδια είναι το πρώτο που βλέπει κανείς: το παράθυρο ανοίγει
  στη σελίδα Browse (κάρτες με εικονίδιο, κατηγορίες), και η Installed δείχνει
  εικονίδια. Εικονίδια μόνο από τον δίσκο (exports ή appstream cache)·
  screenshots από το Flathub δεν έχουν αποφασιστεί.
- **(2026-12-03, απόφαση r-tz) Gaming.** Το slacker-flatpak γίνεται τόπος για
  να στήσει κανείς gaming στο Slackware χωρίς multilib. Νέα όψη Gaming
  (ενότητα 12). **Αλλάζει την απόφαση της 2026-11-15** (ερώτηση 9.2 και
  ενότητα 4): από την όψη Gaming η εφαρμογή **προσθέτει** remotes (Flathub,
  Flathub Beta, GeForce NOW), μόνο στο user, μόνο από σταθερή λίστα, μετά από
  επιβεβαίωση που δείχνει τις εντολές.

---

## 2. Τι δεν θα κάνει (πρόταση)

- Δεν αγγίζει τον slacker, τα pkgtools ή το `/var/adm/packages`. Τα flatpak δεν
  είναι πακέτα Slackware και δεν ανακατεύονται με αυτά.
- Δεν γράφει ποτέ το ίδιο σε αρχεία του flatpak (`/var/lib/flatpak`,
  `~/.local/share/flatpak`, `/etc/flatpak`). Κάθε αλλαγή γίνεται με εντολή `flatpak`.
- Δεν αλλάζει δικαιώματα εφαρμογών (overrides). Αυτό είναι άλλο εργαλείο (π.χ. Flatseal,
  που από 2026-12-05 προσφέρεται ως tool στην όψη Gaming).
- Δεν ανοίγει αρχεία `.flatpakref` / `.flatpakrepo` από το web, γιατί προσθέτουν
  remotes χωρίς να το καταλάβει ο χρήστης. (Εξαίρεση από 2026-12-03: τα τρία
  σταθερά `.flatpakrepo` της όψης Gaming, με επιβεβαίωση και την εντολή μπροστά
  στον χρήστη. Ποτέ από διεύθυνση που δίνει ο χρήστης ή σελίδα.)
- Δεν βάζει αυτόματες ενημερώσεις ή timers. Οι ενημερώσεις γίνονται μόνο όταν τις ζητήσει ο χρήστης.
  (Από 2026-12-03 ο **έλεγχος** για ενημερώσεις γίνεται μόνος του, ενότητα 12·
  η ενημέρωση όχι.)
- Δεν εισάγει νέες μεταβλητές περιβάλλοντος ή ρυθμίσεις χωρίς να συμφωνήσουμε πρώτα.
- Δεν αλλάζει τίποτα στο σύστημα Slackware (sysctl, udev, modules). Η όψη
  Gaming μόνο διαβάζει και δείχνει εντολές (και για το `ntsync`, 2026-12-05).

---

## 3. Ασφάλεια

1. **Δεν τρέχει ως root.** Αν ξεκινήσει ως root, αρνείται, όπως ήδη κάνει το
   slacker-gui (`ROOT_REFUSAL` στο `main.rs`). Ως root, το `flatpak` θα έγραφε
   εγκαταστάσεις user στο `/root` και όλο το GTK θα έτρεχε με δικαιώματα.
2. **Ό,τι κάνει το GUI είναι μια εντολή που μπορείς να τρέξεις κι εσύ.** Κάθε
   ενέργεια δείχνει την ακριβή εντολή `flatpak` πριν τρέξει. Χωρίς shell: τα
   ορίσματα περνούν ως λίστα (argv).
3. **Έλεγχος εισόδου.** Τα app-id ελέγχονται πριν δοθούν στο `flatpak`
   (reverse-DNS, μόνο `[A-Za-z0-9_.-]`, χωρίς αρχικό `-`), όπως το `commands.rs`
   του slacker-gui ελέγχει τα ονόματα πακέτων.
4. **Ποτέ `-y`, `--assumeyes`, `--noninteractive`** σε αλλαγές. Ποτέ `--no-gpg-verify`.
5. **Δικαιώματα εφαρμογής πριν την εγκατάσταση.** Η σελίδα λεπτομερειών δείχνει τα
   permissions από το metadata (`flatpak remote-info --show-metadata` ή
   `flatpak info --show-permissions`), και επισημαίνει όσα ουσιαστικά ανοίγουν το
   sandbox: `filesystem=host` / `home`, `device=all`, πρόσβαση στο
   `org.freedesktop.Flatpak` (επιτρέπει εκτέλεση εκτός sandbox). Είναι
   πληροφορία για τον χρήστη, το GUI δεν απαγορεύει τίποτα.
6. **Remotes χωρίς GPG.** Αν ένα remote έχει απενεργοποιημένο τον έλεγχο GPG,
   φαίνεται με προειδοποίηση στη λίστα.
7. **Τα λάθη του flatpak εμφανίζονται όπως είναι.** Το GUI δεν τα «μεταφράζει» σε
   κάτι πιο ήπιο. Μπορεί να προσθέσει μια γραμμή εξήγησης για γνωστές περιπτώσεις
   (ενότητα 4), αλλά το αρχικό μήνυμα μένει.
8. **Δικό του αρχείο** μόνο ένα, στο `~/.config/slacker-flatpak/`, αν χρειαστεί
   (π.χ. zoom, όπως το slacker-gui). Τίποτα στο `/etc`.

---

## 4. Ιδιαιτερότητες Slackware

Από όσα είδαμε στο δικό σου σύστημα και από τον slacker:

- **Το flatpak δεν είναι μέρος του Slackware.** Έρχεται από conraid, alien, lngn
  κ.ά. Στην εκκίνηση το GUI ελέγχει:
  - αν υπάρχει το `flatpak` (αλλιώς λέει ότι λείπει και από πού μπορεί να το πάρει
    ο χρήστης με τον slacker, χωρίς να το εγκαταστήσει μόνο του),
  - αν υπάρχουν ο `/usr/libexec/flatpak-system-helper` και το D-Bus service του.
    Αν όχι, η εγκατάσταση system εμφανίζεται μόνο για ανάγνωση, με καθαρό μήνυμα.
- **Οι κανόνες polkit διαφέρουν ανά packager.** Το πακέτο του conraid δίνει
  install/uninstall χωρίς κωδικό στο wheel. Άλλο πακέτο μπορεί όχι. Το GUI δεν
  προβλέπει αν θα ζητηθεί κωδικός και δεν το υπόσχεται.
- **elogind και session.** Αν το session δεν είναι ενεργό και τοπικό, το polkit
  ζητά κωδικό root ή αρνείται. Όταν μια ενέργεια system αποτύχει για λόγους
  εξουσιοδότησης, το GUI προσθέτει μία γραμμή: «το session σας μπορεί να μη
  θεωρείται ενεργό από το elogind· δείτε `loginctl show-session`».
- **Polkit agent σε window managers.** Στο Plasma υπάρχει. Σε window managers
  συχνά όχι, και τότε όπου χρειάζεται κωδικός η ενέργεια αποτυγχάνει. Η γραμμή
  εξήγησης το αναφέρει. (Αν μπορούμε να το εντοπίσουμε αξιόπιστα, δεν το ξέρω.)
- **`XDG_DATA_DIRS`.** Αν λείπουν τα `exports/share`, το flatpak το λέει και οι
  εφαρμογές δεν φαίνονται στο μενού. Το GUI δείχνει την προειδοποίηση. Δεν
  αλλάζει αρχεία του συστήματος για να το διορθώσει.
  - **(2026-12-04) Ελέγχθηκε στο σύστημα του r-tz:** στο session του desktop
    το `XDG_DATA_DIRS` είναι **κενό**, άρα οι flatpak εφαρμογές δεν μπαίνουν στο
    μενού. Χωρίς systemd δεν υπάρχει ο environment generator του flatpak· το
    κενό το έχει κάθε χρήστης πακέτου flatpak στο Slackware.
  - Το `pam_env` υπάρχει στο PAM (`auth required pam_env.so` στο
    `system-auth`, χωρίς `conffile=`, και δικό του στα `sddm-autologin`,
    `plasmalogin-autologin`). Άρα μία γραμμή στο `/etc/security/pam_env.conf`
    (`XDG_DATA_DIRS DEFAULT=@{HOME}/.local/share/flatpak/exports/share:/var/lib/flatpak/exports/share:/usr/local/share:/usr/share`)
    θα το έλυνε για όλους. **Δεν δοκιμάστηκε.** Ο r-tz δεν θέλει να πειράξει
    το σύστημα· το slacker-flatpak επίσης δεν το κάνει (απόφαση 2026-11-15).
  - **Απόφαση r-tz (2026-12-04): οδηγίες για τους νέους** που περιμένουν να
    κάνουν κλικ στο μενού. Η προειδοποίηση του Overview λέει ότι οι
    εφαρμογές τρέχουν κανονικά (Open, `flatpak run`), γιατί λείπουν από το
    μενού, τη λύση μόνο για τον χρήστη στο Plasma (αρχείο στο
    `~/.config/plasma-workspace/env/` με `. /etc/profile.d/flatpak.sh`), και
    παραπέμπει στο wiki. Στο wiki νέα ενότητα «Applications not in the menu»
    με τρεις λύσεις (Plasma για τον χρήστη, `pam_env.conf` για όλους με ρητή
    σημείωση ότι αλλάζει ρύθμιση του συστήματος, `.xinitrc`/session script).
  - (2026-12-05, r-tz) Κλειστό: το fix του Plasma δούλεψε σε άλλο PC· το
    θέμα δεν ξανανοίγει. Η προειδοποίηση μένει όπως είναι (μετράει στο banner).
- **Χωρίς systemd** δεν υπάρχουν οι αυτόματες ενημερώσεις που έχουν άλλες
  διανομές. Αυτό είναι σύμφωνο με το ότι οι ενημερώσεις γίνονται μόνο όταν τις ζητήσει ο χρήστης.
- **Διπλές εγκαταστάσεις** (η περίπτωση του Sober): η ίδια εφαρμογή σε user και
  system, με διαφορετική έκδοση. Η σελίδα Installed τη δείχνει μία φορά με
  σήμανση «εγκατεστημένη δύο φορές» και τις δύο εκδόσεις. Ποια ξεκινά θα το
  δείχνουμε μόνο αφού επιβεβαιώσουμε πώς το αποφασίζει το flatpak (ενότητα 10).

- **(2026-11-15) polkit στο Slackware, όπως ελέγχθηκε.** Το `50-default.rules`
  του Slackware ορίζει διαχειριστή μόνο τον root (`unix-user:root`), και στο
  `/etc/polkit-1/rules.d` του r-tz δεν υπάρχει κάτι που να το αλλάζει. Με τον
  κανόνα του upstream για το wheel (ίδιος στο πακέτο του conraid και του lngn):

  | Ενέργεια στο system-wide | Χρήστης στο wheel | Χρήστης εκτός wheel |
  |---|---|---|
  | install, uninstall | χωρίς κωδικό | κωδικός του root, κρατιέται για λίγο |
  | update | χωρίς κωδικό | χωρίς κωδικό |
  | enable/disable remote (`configure-remote`) | κωδικός του root, κρατιέται για λίγο | κωδικός του root, κρατιέται για λίγο |

  Το slacker-flatpak δεν βλέπει ποτέ κωδικούς· τους ζητά ο polkit agent.
- **(2026-11-15) Απόφαση: δεν είναι δική μας ευθύνη πώς είναι πακεταρισμένο ή
  στημένο το flatpak.** Το slacker-flatpak δεν προβάλλει το flatpak· δείχνει τι
  έχει το σύστημα και τρέχει το flatpak. Αν λείπει polkit agent (custom WM ή
  desktop), remote ή κάτι άλλο, ευθύνεται όποιος το πακετάρισε ή το έστησε.
  Το πρόγραμμα μόνο λέει καθαρά τι λείπει και δείχνει το λάθος του flatpak όπως
  είναι. ~~Δεν στήνει και δεν προτείνει remotes πέρα από όσα ήδη δείχνει η
  σελίδα Remotes~~ (άλλαξε 2026-12-03: η όψη Gaming προσθέτει τρία remotes στο
  user, ενότητα 12). Δεν ψάχνει για polkit agent.
- **Πακέτο του lngn** (flatpak 1.18.4, ελέγχθηκε το
  `flatpak-1.18.4-x86_64-6_lngn.txz`): helper και D-Bus service (ως root),
  κανόνας polkit του upstream, `profile.d/flatpak.sh` και `.csh`. Το Flathub
  μπαίνει στο system-wide από το `/etc/flatpak/remotes.d` (ελέγχθηκε σε
  container: το `flatpak remote-list --system` το προσθέτει). Το
  `remote-add --user` του doinst.sh το βάζει μόνο στον root, οπότε ο χρήστης
  δεν έχει remote στη δική του εγκατάσταση και το Install στο user λέει ότι
  λείπει. Οδηγίες για τον χρήστη υπάρχουν στο README του πακέτου. Από την
  2026-12-03 το Add της όψης Gaming το λύνει για τον χρήστη με ένα κλικ.
- **Πακέτο του SBo** (flatpak 1.12.7): δεν μας απασχολεί για την ώρα (παλιό).
  Το slacker-flatpak έχει ελεγχθεί με την έξοδο του 1.14 και του 1.18.

---

## 5. Από πού παίρνει τα δεδομένα

**Πρόταση: το `flatpak` CLI**, με τον ίδιο τρόπο που το slacker-gui διαβάζει τον slacker:

- Εντολές ανάγνωσης με `--columns=` (έξοδος με tabs), π.χ.
  `flatpak list --app --columns=application,name,version,branch,installation,origin,size,active`,
  `flatpak remotes --columns=name,url,options,installation`,
  `flatpak remote-ls --updates --columns=...`.
- Τρέχουν με `LC_ALL=C`/`LANG=C`, όπως ήδη κάνει το `runner.rs` του slacker-gui,
  ώστε η έξοδος να μην αλλάζει με τη γλώσσα.
- Κάθε parser έχει δικά του tests με fixtures (πραγματική έξοδος, όπως αυτή που μου έστειλες).

Γιατί το CLI και όχι η βιβλιοθήκη `libflatpak`:
- Το GUI κάνει ακριβώς ό,τι κάνει ο χρήστης στο τερματικό (σημείο 3.2).
- Η αρχιτεκτονική είναι ίδια με του slacker-gui, οπότε ο κώδικας είναι γνώριμος.
- Δεν δένουμε το GUI με την έκδοση του `libflatpak` κάθε packager.

Για Browse/Discover (κατηγορίες, εικονίδια): τα δεδομένα AppStream που ήδη
κατεβάζει το flatpak ανά remote (κάτω από `appstream/<remote>/<arch>/active/`
σε κάθε εγκατάσταση). Μόνο ανάγνωση. Ανανέωση με `flatpak update --appstream`.
Για αυτό χρειάζονται δύο crates (XML και gzip). Θα σου τα προτείνω ονομαστικά πριν μπουν.

---

## 6. Σελίδες

Ίδια διάταξη με το slacker-gui: πλαϊνή στήλη, BreakpointBin, ίδιο πλαίσιο
παραθύρου (`frame_mode` με τους ίδιους κανόνες GNOME και `SLACKER_GUI_FRAME`).
Αν θα διαβάζει την ίδια μεταβλητή ή καμία είναι ερώτηση (ενότητα 9).

Ο πίνακας περιγράφει τις σελίδες ως την 0.4. Η διάταξη από την 0.5 είναι
στην ενότητα «Διάταξη από την 0.5» πιο κάτω.

| Σελίδα | Τι δείχνει | Τι αλλάζει |
|---|---|---|
| Overview | flatpak (έκδοση), helper, εγκαταστάσεις, remotes, προειδοποιήσεις (EOL runtimes, διπλές εφαρμογές, `XDG_DATA_DIRS`) | τίποτα |
| Installed | εφαρμογές με εγκατάσταση, έκδοση, origin, μέγεθος· φίλτρο user/system | uninstall (με `[Y/n]`) |
| Updates | διαθέσιμες ενημερώσεις ανά εγκατάσταση | update ανά εγκατάσταση ή ανά εφαρμογή |
| Search | `flatpak search` | install, με επιλογή user/system |
| Browse | κατηγορίες από AppStream | install |
| Remotes | remotes ανά εγκατάσταση, URL, GPG | v1: τίποτα (ερώτηση 9) |
| Runtimes | runtimes, ποια είναι EOL, ποια δεν χρησιμοποιούνται | `flatpak uninstall --unused` με τη λίστα του flatpak |

Κάθε αλλαγή ανοίγει το ίδιο παράθυρο συναλλαγής με το slacker-gui: φαίνεται η
εντολή, η έξοδος ζωντανά, και η ερώτηση `[Y/n]` με κουμπιά.

---

## 7. Δομή κώδικα (πρόταση)

- Rust, ίδιες εκδόσεις με το slacker-gui: gtk4 0.11, libadwaita 0.9, edition 2021, `rust-version = "1.92"`.
- Ελέγχεται κι αυτό από το `scripts/check-msrv.sh`, με μία προσθήκη στο script.
- Κοινά κομμάτια (runner, παράθυρο συναλλαγής, frame) **αντιγράφονται**, όχι
  κοινό crate, για να μην αλλάξει τίποτα στο slacker-gui. Αν ενωθούν αργότερα,
  τότε τα ενοποιούμε.

```
slacker-flatpak/
  Cargo.toml
  src/
    main.rs        άρνηση root, app-id, έναρξη
    window.rs      πλαίσιο, πλαϊνή στήλη, σελίδες
    gaming.rs      λίστες και έλεγχοι ανάγνωσης της όψης Gaming (από 2026-12-03)
    runner.rs      εκτέλεση flatpak (LC_ALL=C), pty για τις ερωτήσεις
    checks.rs      flatpak / helper / session / XDG_DATA_DIRS
    commands.rs    όλες οι εντολές flatpak σε ένα σημείο, με έλεγχο εισόδου
    parse/         list, remotes, updates, search, info, appstream
    pages/         overview, installed, updates, search, browse, remotes, runtimes
    confirm.rs     παράθυρο συναλλαγής
  fixtures/        πραγματικές έξοδοι flatpak για τα tests
```

---

## 8. Φάσεις

1. **v0.1, μόνο ανάγνωση:** Overview, Installed, Remotes, Runtimes, έλεγχοι.
   Μηδενικός κίνδυνος. Ήδη δείχνει το πρόβλημα του Sober.
2. **v0.2:** Updates και uninstall, με το παράθυρο συναλλαγής και `[Y/n]`.
3. **v0.3:** Search και install, με δικαιώματα εφαρμογής πριν την εγκατάσταση.
4. **v0.4:** Browse με AppStream και εικονίδια.
5. **v0.5:** επανασχεδιασμός του παραθύρου (δες «Διάταξη από την 0.5»),
   Open για τις εγκατεστημένες εφαρμογές, εικονίδια στο μέγεθος που δείχνονται.
6. **v0.6:** στοιχεία από το appstream (Verified, developer, license, website),
   pinned runtimes, έλεγχος με `repair --dry-run`, δεδομένα εφαρμογών που δεν
   είναι πια εγκατεστημένες, τέλος στο τρέμουλο του παραθύρου συναλλαγής (δες
   «Αλλαγές στην 0.6»).
7. Μετά από δοκιμή σε άλλα συστήματα (window managers, άλλο πακέτο flatpak).
   Ένωση ή κουμπί στο slacker-gui: ακυρώθηκε (2026-11-15)· δεν θα ενωθεί ποτέ (2026-12-05).
   Ελέγχθηκε σε window managers και X11 (r-tz) και το πακέτο του lngn.
8. **Gaming** (2026-12-03): ενότητα 12.

### Διάταξη από την 0.5

Ένα παράθυρο με τρεις όψεις στην κεφαλίδα (Explore, Installed, Updates). Σε
στενό παράθυρο (κάτω από 760sp) οι όψεις πάνε στο κάτω μέρος. (Από 2026-12-03
τέσσερις: και Gaming.)

- **Explore** (Browse και Search σε ένα): κατηγορίες κάθετα στο πλάι, με
  πλήθος· σε στενό παράθυρο γίνονται drop-down δίπλα στην αναζήτηση. Μπάρα
  αναζήτησης που φιλτράρει καθώς γράφεις (όνομα, περιγραφή, ID) μέσα στην
  κατηγορία. Οι εφαρμογές σε πλέγμα από κάρτες (GridView: φτιάχνονται μόνο οι
  κάρτες που φαίνονται). Δεν τρέχει πια `flatpak search`· τα ίδια δεδομένα
  appstream διαβάζονται απευθείας από τον δίσκο.
- **Σελίδα εφαρμογής** (κλικ σε κάρτα ή γραμμή): εικονίδιο, όνομα, περιγραφή,
  ID, branch, remote. Αν είναι εγκατεστημένη, μία γραμμή ανά εγκατάσταση με
  Open και Uninstall (και Reinstall από 2026-12-03, ενότητα 12). Αν όχι, Install (το ίδιο παράθυρο εγκατάστασης με την
  0.4). Από κάτω ό,τι λέει το flatpak (`info` και δικαιώματα, ή `remote-info`).
- **Installed**: εφαρμογές ανά εγκατάσταση, με Open σε κάθε γραμμή. Τα
  runtimes κρυμμένα, με διακόπτη «Show runtimes» (όχι αποθηκευμένος). Remove
  Unused εκεί.
- **Updates**: όπως στην 0.4· αριθμός πάνω στην όψη μετά τον έλεγχο.
- **Remotes** και **Overview and Checks**: στο μενού. Τα remotes διαβάζονται
  με `flatpak remotes --show-disabled` (χωρίς αυτό τα απενεργοποιημένα δεν
  φαίνονται καθόλου). Κάθε remote έχει διακόπτη: `flatpak remote-modify
  --user|--system --enable|--disable ΟΝΟΜΑ`. Η απενεργοποίηση ζητάει
  επιβεβαίωση, η ενεργοποίηση όχι· για το system-wide αποφασίζει το polkit
  μέσω του helper. Προσθήκη και αφαίρεση remote δεν γίνονται από τη σελίδα
  Remotes (γίνονται από την όψη Gaming για Flathub, Flathub Beta, GeForce NOW
  στο user, ενότητα 12· η σημείωση της σελίδας το λέει από 2026-12-05).
  Remote χωρίς URL (το `ΟΝΟΜΑ-origin` που φτιάχνει το flatpak όταν
  εγκαθιστάς από αρχείο `.flatpak`) δεν έχει διακόπτη, μόνο την ετικέτα «from
  a .flatpak file». Η προειδοποίηση «GPG verification is off» μετράει μόνο
  ενεργά remotes.
  Κάτω από τη λίστα, «Other remotes you can add»: Flathub Beta και Fedora, ως
  εντολές `--user` προς αντιγραφή, με σύνδεσμο στη σελίδα του κάθε έργου. Η
  εφαρμογή δεν τις τρέχει. Αν ο χρήστης έχει ήδη remote με το ίδιο όνομα,
  γράφει «already added for your user».
- **Pinned runtimes**: διαβάζονται με `flatpak pin --user|--system`· στο
  Installed (με τα runtimes ανοιχτά) όσα είναι pinned έχουν την ετικέτα
  «pinned», με την εντολή για ξεκάρφωμα στο tooltip. Το Remove Unused δεν
  σβήνει ποτέ pinned runtime.
- **Website**: η σελίδα εφαρμογής δείχνει σύνδεσμο στο `<url type="homepage">`
  του appstream, μόνο αν είναι http(s).
- **Check the installations** (Overview): `flatpak repair --user|--system
  --dry-run`, δεν αλλάζει τίποτα. Η πραγματική επισκευή μένει στο τερματικό:
  σβήνει πρώτα ό,τι είναι χαλασμένο και μετά το ξανακατεβάζει, και εφαρμογή
  από αρχείο `.flatpak` δεν ξανακατεβαίνει (το είδαμε στο σύστημα του r-tz).
- **Ξεχωριστό πρόγραμμα** (απόφαση r-tz, 2026-11-14), με δικό του `.desktop`
  και εικονίδια στο `data/` (ίδια δομή με το slacker-gui, χωρίς αρχείο polkit).
  Εικονίδιο: το πλακίδιο του slacker-gui με πλέγμα εφαρμογών· ένα πλακίδιο στο
  πορτοκαλί του νήματος με τον λάβρυ.
- **Εντολές τερματικού**: η σελίδα κάθε εφαρμογής δείχνει τις ίδιες ενέργειες
  ως εντολές (`flatpak run`, `flatpak uninstall`, ή `flatpak install` για κάθε
  εγκατάσταση όπου το remote υπάρχει και είναι ενεργό).
- **Banner**: «N things worth a look» όταν οι έλεγχοι βρήκαν κάτι ή το flatpak
  έγραψε μηνύματα· το Show ανοίγει το Overview.
- **Open**: `flatpak run --user|--system --branch=BRANCH ID`, με το περιβάλλον
  του χρήστη (όχι το `LC_ALL=C.UTF-8` των πινάκων), έξοδος σε /dev/null. (Από
  2026-12-05 ελέγχει πρώτα αν τρέχει ήδη· ενότητα 12, τρίτος γύρος.)
- **Εικονίδια**: φορτώνονται στο μέγεθος που δείχνονται επί την κλίμακα της
  οθόνης, όχι ολόκληρο το 128×128, και κρατιούνται (ως 800, μετά η μνήμη
  αδειάζει). Αφορμή: σημάδια δίπλα σε γράμματα με τους GPU renderers του GTK
  όταν φορτώνονταν πολλά εικονίδια (με `GSK_RENDERER=cairo` δεν υπήρχαν).

### Αλλαγές στην 0.6

- **Verified, developer, license**: από το appstream (`flathub::verification::*`,
  `<developer><name>` ή `<developer_name>`, `<project_license>`). Μόνο ό,τι
  υπάρχει ήδη στον δίσκο· βαθμολογίες και σχόλια δεν υπάρχουν στο appstream,
  οπότε δεν δείχνονται.
- **Τρέμουλο στο παράθυρο συναλλαγής**: το παλιό έγραφε όλο το κείμενο κάθε
  40 ms, και η θέση ανεβοκατέβαινε. Τώρα αλλάζει μόνο το τέλος που διαφέρει
  και η προβολή μένει στην τελευταία γραμμή. Ελέγχθηκε με 25 στιγμιότυπα: 13
  διαφορετικές εικόνες πριν, 1 μετά.
- **Κείμενο του Stop**: «Stopping it now can leave the change half done» (πριν
  έλεγε update, ενώ ισχύει για κάθε αλλαγή).
- **Μετά από Stop σε install**: μια γραμμή ακόμα, «Parts installed before the
  stop stay. Remove Unused (Installed, Show runtimes) takes away the ones
  nothing needs.» Η συναλλαγή του flatpak δεν είναι ατομική: ό,τι
  εγκαταστάθηκε πριν το Stop μένει (το είδαμε με το Locale του 1Password).
- **Data of uninstalled applications** (Overview and Checks, όπως το Warehouse):
  φάκελοι στο `~/.var/app` εφαρμογών που δεν είναι εγκατεστημένες σε καμία
  εγκατάσταση, με το μέγεθός τους. Delete μόνο μετά από επιβεβαίωση. Πριν
  σβήσει ξαναελέγχει: έγκυρο ID, όχι εγκατεστημένη, ακριβώς
  `~/.var/app/ID`, πραγματικός φάκελος (όχι symlink). Symlinks ούτε
  δείχνονται ούτε ακολουθούνται. Η ομάδα κρύβεται όταν δεν μένει τίποτα. Μόνο
  τα δεδομένα του ίδιου του χρήστη· δεν αγγίζει τίποτα του flatpak.

### Αλλαγές μετά την 0.6.0 (2026-11-15)

- **Update ανά εφαρμογή**: κάθε γραμμή στο Updates έχει «Update…», που τρέχει
  `flatpak update --user|--system ID//BRANCH` στο παράθυρο συναλλαγής, με το
  `[Y/n]`. Το «Update…» ολόκληρης εγκατάστασης μένει. ~~Μετά από κάθε αλλαγή η
  λίστα γυρίζει στο «Not checked yet», όπως πριν· δεν γίνεται αυτόματος έλεγχος
  (θέλει δίκτυο).~~ (άλλαξε 2026-12-03: αυτόματος έλεγχος, ενότητα 12.)
- **End of life**: το `flatpak list` διαβάζεται με τη στήλη `options`, όπου το
  flatpak γράφει `eol=ΛΟΓΟΣ` στο install ή update. Overview: ομάδα «End of
  life» με τον λόγο, και για runtime ποιες εφαρμογές το χρησιμοποιούν.
  Installed: ετικέτα «end of life» (ο λόγος στο tooltip). Μόνο πληροφορία· το
  banner **δεν** τα μετράει (απόφαση r-tz: συνήθως δεν διορθώνονται από τον
  χρήστη και θα κρατούσαν το banner αναμμένο).
- Αποφάσεις της ίδιας μέρας: πλαίσιο παραθύρου όπως είναι (καμία μεταβλητή)·
  δικαιώματα εφαρμογής μόνο πληροφορία· όχι screenshots (θέλουν λήψη από το
  δίκτυο σε κάθε σελίδα)· καμία σύνδεση με το slacker-gui (ούτε κουμπί)· τα
  fixtures του `flatpak search` που δεν χρησιμοποιούνται θα τα δούμε στο τέλος.

---

## 9. Ερωτήσεις για σένα

1. ~~Προεπιλογή εγκατάστασης~~: αποφασίστηκε, user.
2. ~~Remotes / κουμπί «πρόσθεσε το Flathub»~~: όχι (2026-11-15). Τα remotes τα
   στήνει ο packager ή ο χρήστης· η εφαρμογή κάνει μόνο enable/disable.
   **Άλλαξε 2026-12-03 (r-tz):** η όψη Gaming προσθέτει Flathub, Flathub Beta
   και GeForce NOW στο user, με επιβεβαίωση (ενότητα 12).
3. ~~Πλαίσιο παραθύρου~~: όπως είναι, καμία μεταβλητή (2026-11-15).
4. ~~Δικαιώματα εφαρμογής~~: μόνο πληροφορία (2026-11-15).
5. ~~Γλώσσα GUI~~: αποφασίστηκε, αγγλικά.
6. ~~Πακετάρισμα~~: αργότερα, από τον r-tz· για την ώρα `cargo build`.

---

## 10. Τι δεν ξέρω ακόμα

- Ποια εγκατάσταση ξεκινά όταν μια εφαρμογή υπάρχει σε user και system. Η
  τεκμηρίωση του `flatpak run` (1.18.4) λέει: πρώτα η user, μετά οι system.
  Θα το επιβεβαιώσουμε με `flatpak ps` πριν το δείξει το GUI.
- Αν υπάρχει αξιόπιστος τρόπος να βρεθεί αν τρέχει polkit agent.
- Τι ακριβώς χρειάζεται sudo στο pc του γιου σου (εκκρεμεί ο έλεγχος εκεί).
- (Gaming) Αν ένα runtime extension (NVIDIA GL, Vulkan layer) εγκατεστημένο στο
  system-wide το βρίσκει εφαρμογή του user. Η όψη Gaming το μετράει ως
  «installed» αν υπάρχει σε οποιαδήποτε εγκατάσταση. (2026-12-05: στο σύστημα
  του r-tz το GL της NVIDIA είναι και στις δύο, οπότε δεν φάνηκε· δεν αξίζει
  να σβηστεί το αντίγραφο του user για να το μάθουμε.)

Ελέγχθηκαν:
- **(2026-12-05) `.flatpakrepo` της NVIDIA:** έχει `GPGKey`, άρα το remote
  GeForceNOW μπαίνει με έλεγχο υπογραφής.
- **(2026-12-05) GL32:** δεν χρειάζεται δικό του βήμα. Το `flatpak install` του
  Steam (σύστημα r-tz, οδηγός 595.99.02) έφερε μόνο του `Compat.i386`,
  `GL32.default` (26.08, 26.08-extra) και `GL32.nvidia-595-99-02//1.4`. Μέσα στο
  sandbox του Steam φαίνονται τα `/usr/lib/x86_64-linux-gnu/GL/nvidia-595-99-02`
  και `/usr/lib/i386-linux-gnu/GL/nvidia-595-99-02`. Το Next step έδειξε
  «Ready to play».
- **(2026-12-05) IDs:** Sober, Prism, Protontricks, Flatseal υπάρχουν στο Flathub.
  Τα MangoHud, gamescope, vkBasalt έχουν branch 26.08 (και παλιότερα).
- **`libflatpak` crate:** συντηρείται (0.7.0, Νοέμβριος 2025), αλλά εξαρτάται
  από glib/gio 0.21, ενώ το gtk4 0.11 φέρνει glib 0.22. Δεν ταιριάζει· μένουμε στο CLI.
- **Πακέτο του conraid:** χτίζεται με τις προεπιλογές του upstream. Το rule για
  το wheel είναι του upstream (`privileged_group=wheel`), ο helper είναι ενεργός,
  `systemd=disabled`. Το upstream εγκαθιστά `/etc/profile.d/flatpak.sh` για το
  `XDG_DATA_DIRS`, που διαβάζεται μόνο σε login shell· πιθανότατα γι' αυτό λείπει
  σε session που ξεκινά από display manager (εκτίμηση· 2026-12-04 φάνηκε κενό
  στο session του r-tz, ενότητα 4).

---

## 11. Τι έδειξε ένα πραγματικό `flatpak update` (χωρίς sudo)

- Το update χωρίς όρισμα κάνει **δύο συναλλαγές**, πρώτα system και μετά user,
  η καθεμία με δικό της πίνακα. Καμία δεν ζήτησε κωδικό.
- Μέσα σε μία συναλλαγή μπορεί να έρθουν **πολλές ερωτήσεις** `[Y/n]`
  (π.χ. «Required runtime ... Do you want to install it?» για κάθε εφαρμογή).
  Το παράθυρο συναλλαγής πρέπει να χειρίζεται όσες ερωτήσεις έρθουν, όχι μόνο μία.
- **Νέα δικαιώματα σε update:** «New org.vinegarhq.Sober permissions: tags
  [proprietary]». Ένα update μπορεί να δώσει σε εφαρμογή νέα δικαιώματα. Το GUI
  πρέπει να το δείχνει καθαρά, όχι να χάνεται μέσα στην έξοδο (ζήτημα ασφάλειας).
- Ο πίνακας έχει στήλη Op: `u` update, `i` install, `r` remove. Το flatpak
  **αφαιρεί μόνο του** runtimes που έγιναν EOL και δεν χρειάζονται (εδώ
  `org.kde.Platform 6.8`). Το GUI πρέπει να δείχνει και τα `r`.
- Μηνύματα EOL με τις εφαρμογές που τα χρησιμοποιούν: χρήσιμα για το Overview.
- Στο τέλος: «Error updating appstream ... No such ref ... in remote sober». Ένα
  user remote χωρίς appstream βγάζει λάθος αφού οι ενημερώσεις πέτυχαν. Το GUI
  δεν πρέπει να πει «απέτυχε το update» για κάτι τέτοιο· δείχνει ότι οι
  ενημερώσεις ολοκληρώθηκαν και το λάθος του appstream χωριστά. Δείχνει επίσης
  γιατί η σελίδα Remotes χρειάζεται: το remote `sober` μπήκε από αλλού.
  Το exit code ήταν **0** παρά το «Error updating». Άρα το GUI δεν μπορεί να
  βασιστεί μόνο στο exit code: διαβάζει και τις γραμμές `Error` της εξόδου και
  τις δείχνει ως προειδοποίηση, χωρίς να αλλάζει το αποτέλεσμα της συναλλαγής.
- Αυτή η έξοδος θα μπει στα `fixtures/` για τα tests.

---

## 12. Gaming (2026-12-03)

Στόχος (r-tz): ο χρήστης του Slackware να στήνει gaming από ένα μέρος, χωρίς
multilib. Οι launchers του Flathub φέρνουν τα 32-bit κομμάτια τους ως runtime
extensions του Flatpak (Compat.i386, GL32), όχι από το σύστημα.

Νέα όψη **Gaming** (τέταρτη στην κεφαλίδα, εικονίδιο `input-gaming-symbolic`).
Όλα πάνε στο **user**· το system-wide φαίνεται, δεν αλλάζει. Οι λίστες είναι
στο `src/gaming.rs`, σταθερές στον κώδικα.

1. **Remotes**: Flathub, Flathub Beta, GeForce NOW (NVIDIA), με σύνδεσμο στη
   σελίδα του καθενός.
   - Λείπει: **Add…** → διάλογος με τις δύο εντολές → `flatpak remote-add
     --user --if-not-exists ΟΝΟΜΑ https://….flatpakrepo` και μετά `flatpak
     update --appstream --user ΟΝΟΜΑ` (το remote-add δεν κατεβάζει τον
     κατάλογο· ελέγχθηκε με flatpak 1.14.6).
   - Μετά το remote-add ξαναδιαβάζονται τα remotes: αν το νέο remote βγήκε με
     `no-gpg-verify`, σταματά, δεν κατεβάζει κατάλογο και δείχνει την εντολή
     `flatpak remote-delete --user ΟΝΟΜΑ`. Το flatpak το κάνει σιωπηλά όταν το
     `.flatpakrepo` δεν έχει `GPGKey` (ελέγχθηκε). Δεν το σβήνει μόνο του.
   - Απενεργοποιημένο στο user: **Enable** (`remote-modify --user --enable`).
   - Υπάρχει μόνο στο system-wide: ετικέτα «set up system-wide» και Add για το user.
   - Το `commands::remote_add` δέχεται μόνο `https://…/….flatpakrepo`, ποτέ
     `--no-gpg-verify`.
2. **Launchers and tools**: Steam (`com.valvesoftware.Steam`, πακέτο του
   Flathub, όχι της Valve), Heroic, Lutris, Bottles, ProtonPlus, ProtonUp-Qt,
   RetroArch, Prism Launcher, Sober, GeForce NOW (`com.nvidia.geforcenow//master`
   από το remote GeForceNOW, το runtime του από το Flathub). (Από 2026-12-05 και
   Protontricks, Flatseal· τρίτος γύρος.)
   - Όνομα και εικονίδιο από τον κατάλογο αν υπάρχει.
   - Εγκατεστημένο: ετικέτα ανά εγκατάσταση και **Open**.
   - Αλλιώς, με το remote ενεργό στο user: **Install…** → το ίδιο παράθυρο
     εγκατάστασης με το Explore (`remote-info`, μετά `[Y/n]` του flatpak).
   - Χωρίς remote: ετικέτα «needs the … remote (step 1)».
   - Κλικ στη γραμμή ανοίγει τη σελίδα εφαρμογής, όταν ο κατάλογος την έχει
     (άλλαξε στον δεύτερο γύρο: εγκατεστημένη ανοίγει πάντα).
3. **Graphics**:
   - NVIDIA: διαβάζεται το `/sys/module/nvidia/version`. Για `580.126.09`
     ελέγχονται τα `org.freedesktop.Platform.GL.nvidia-580-126-09//1.4` και
     `GL32…//1.4` (branch 1.4 όπως στο Flathub). Αν λείπουν: Install… στο
     παράθυρο συναλλαγής. Χωρίς NVIDIA: «AMD και Intel έχουν Mesa από το runtime».
   - Vulkan layers MangoHud και gamescope, για κάθε branch του
     `org.freedesktop.Platform` στο user. Αν δεν υπάρχει Platform ακόμα, το λέει.
     (Άλλαξε στον δεύτερο γύρο: μόνο τα branches των εγκατεστημένων launchers·
     στον τρίτο: και vkBasalt, με το όνομα του launcher σε κάθε γραμμή.)
4. **Your system** (μόνο ανάγνωση, εντολές μόνο ως κείμενο):
   - `/dev/uinput`: εγγράψιμο από τον χρήστη (`access(W_OK)`), μη εγγράψιμο
     (σύνδεσμος στο ValveSoftware/steam-devices) ή απών (`modprobe uinput` ως root).
   - `vm.max_map_count`: κάτω από 1048576 δείχνει `sysctl -w` και αρχείο στο
     `/etc/sysctl.d/` (το rc.S του -current τρέχει `sysctl -e --system`).
   - (Τρίτος γύρος) Valve's controller rules (steam-devices) και `/dev/ntsync`.

Κάτω από τη σελίδα, οι εντολές που οδηγούν τα κουμπιά, όπως στις άλλες σελίδες.

### Δεύτερος γύρος (2026-12-03, μετά τη δοκιμή του r-tz)

Αφορμή: «εγώ είμαι χρήστης τώρα, πώς ξέρω τι να κάνω;». Αποφάσεις r-tz: όλα.

- **Next step** στην κορυφή: ένα πράγμα κάθε φορά, με αυτή τη σειρά: Add (ή
  Enable) Flathub, Install a launcher, NVIDIA GL, NVIDIA GL32 (μόνο αν υπάρχει
  launcher με Wine/Proton: Steam, Heroic, Lutris, Bottles), αλλιώς «Ready to
  play». Μόνο τα απαραίτητα· τα optional δεν εμφανίζονται ποτέ εκεί.
  Λογική στο `gaming::next_step`, με tests.
- Ετικέτες **needed / optional** (Flathub needed, Beta optional, GeForce NOW
  «only for GeForce NOW», εργαλεία Proton optional, layers optional, GL32
  «needed for Steam and Wine», max_map_count optional).
- Κάθε launcher λέει πότε τον διαλέγεις («Start here if you have a Steam library»).
- «added» → «set up for your user» (ήταν παραπλανητικό για remote που μπήκε από τερματικό).
- **Remove…** για remote του user: διάλογος και μετά `flatpak remote-delete
  --user ΟΝΟΜΑ` στο παράθυρο συναλλαγής, ποτέ `--force`. Ελέγχθηκε: με
  εγκατεστημένα refs το flatpak ρωτά «Remove them? [y/n]»· στο No βγάζει
  «Can't remove remote … with installed refs», exit 1, τίποτα δεν αλλάζει.
- **Reinstall…** στη σελίδα κάθε εγκατεστημένης εφαρμογής (όλη η εφαρμογή, όχι
  μόνο Gaming): `flatpak install --reinstall --user|--system ORIGIN ID//BRANCH`,
  μόνο αν το origin υπάρχει ενεργό στην ίδια εγκατάσταση και δεν είναι
  remote αρχείου `.flatpak`. Ελέγχθηκε: τα δεδομένα στο `~/.var/app` μένουν·
  **αν η εγκατάσταση αποτύχει στη μέση, η εφαρμογή μένει απεγκατεστημένη** (το
  είδαμε με χαλασμένο system bus στο sandbox). Το γράφει η σημείωση της σελίδας.
- Η γραμμή εγκατεστημένης εφαρμογής στο Gaming ανοίγει πάντα τη σελίδα της
  (από το `flatpak list`), ακόμα και χωρίς κατάλογο.
- **Layers μόνο για τα branches που παίρνουν οι εγκατεστημένοι launchers:**
  διαβάζεται το metadata στον δίσκο, πρώτα της εφαρμογής και μετά του runtime
  της, η ομάδα `[Extension org.freedesktop.Platform.VulkanLayer]`: `versions`,
  αλλιώς `version`, αλλιώς το branch του ίδιου (flatpak-metadata(5)). Αν ένα
  αρχείο δεν διαβάζεται, προσφέρονται όλα τα branches του Platform στο user.
  Χωρίς launcher: «they show up once a launcher is installed». Ελέγχθηκε στο
  σύστημα του r-tz (`flatpak info --show-metadata`): όλα έχουν την ομάδα, με
  `version` και άλλοτε με κενά γύρω από το `=`, άλλοτε χωρίς. freedesktop 24.08 →
  24.08, GNOME 47 → 24.08, GNOME 51 → 26.08, KDE 6.10 → 25.08, KDE 6.11 → 25.08.

### Αυτόματος έλεγχος ενημερώσεων (2026-12-03, απόφαση r-tz)

**Αλλάζει την απόφαση της 2026-11-15** («δεν γίνεται αυτόματος έλεγχος, θέλει
δίκτυο»). Τώρα:
- Ο έλεγχος (`flatpak remote-ls --updates`, ανά remote, μόνο ανάγνωση) τρέχει
  μόνος του στο background όταν ανοίγει το παράθυρο και μετά από κάθε αλλαγή
  στο παράθυρο συναλλαγής, αφού ξαναδιαβαστούν οι πίνακες. Ο αριθμός πάνω στο
  Updates φαίνεται χωρίς να πατηθεί κάτι.
- Μετά από αλλαγή, μέχρι να τελειώσει ο νέος έλεγχος, μένουν οι ενημερώσεις της
  **άλλης** εγκατάστασης· της εγκατάστασης που άλλαξε φεύγουν. Παράδειγμα
  (sandbox): 2 (user + system) → update user → 1, μένει το system.
- Έλεγχος που ζητήθηκε ενώ τρέχει άλλος τρέχει ξανά μόλις τελειώσει.
- Χωρίς δίκτυο το παράθυρο ανοίγει κανονικά· τα λάθη των remotes φαίνονται στο
  Updates («Messages from flatpak»), το banner δεν τα μετράει.
- ~~Το Add/Enable/Remove remote και το Refresh **δεν** ξαναελέγχουν μόνα τους.~~
  (άλλαξε 2026-12-05: ξαναελέγχουν· τρίτος γύρος.)

Επίσης 2026-12-03: στο παράθυρο εγκατάστασης (κοινό με το Explore), κάτω από
τις επιλογές user/system-wide, η γραμμή «Your user's Flatpak is the usual
choice. System-wide only if other users of this computer should have it too;
its remotes must be set up there.» (απόφαση r-tz).

### Zoom (2026-12-04, απόφαση r-tz)

- Αντιγραφή του `slacker-gui/src/zoom.rs` (απόφαση: τα κοινά αντιγράφονται):
  Ctrl με `+`/`-`/`0` και Ctrl με τη ροδέλα, βήμα 10%, 70% έως 250%,
  αποθήκευση στο `~/.config/slacker-flatpak/zoom` (ενότητα 3.8 το προέβλεπε).
  Toast με το νέο μέγεθος.
- Διαφορά από το slacker-gui: το libadwaita καρφώνει σε pt τα `.heading`,
  `.caption`, `.title-*`, οπότε με μόνο το `font-size` του παραθύρου αυτά
  έμεναν ίδια (το είδαμε στο sandbox: κάρτες, banner, μετρητές). Το
  slacker-gui τα έχει ως λόγους στο `style.css`· το slacker-flatpak δεν έχει
  stylesheet, οπότε οι ίδιοι λόγοι φορτώνονται **μόνο όταν το zoom δεν είναι
  100%**. Στο 100% δεν φορτώνεται τίποτα: ελέγχθηκε pixel προς pixel ότι
  Explore, Installed, Updates, Gaming είναι ίδια με πριν (εκτός από τον αριθμό
  του Updates, που άλλαξε από τον αυτόματο έλεγχο).
- Ελέγχθηκε στο 120% και 150%: όλες οι όψεις, Overview, σελίδα εφαρμογής,
  παράθυρο συναλλαγής. Όριο: ~~οι κάρτες του Explore και τα εικονίδια έχουν
  σταθερό μέγεθος, οπότε τα μεγάλα ονόματα κόβονται νωρίτερα~~ (άλλαξε
  2026-12-05: ακολουθούν το zoom)· οι γραμμές με εντολές (monospace) σπάνε σε
  περισσότερες γραμμές.

~~**Γνωστό όριο (προϋπήρχε):** αν το runtime υπάρχει σε δύο remotes του user, το
flatpak ρωτάει «Which do you want to install (0 to abort)? [0-2]», που το
παράθυρο συναλλαγής δεν απαντά (μόνο Stop).~~ Λύθηκε 2026-12-05 (τρίτος γύρος).

### Τρίτος γύρος (2026-12-05)

Αφορμή: λίστα προτάσεων από άλλο AI, που ο r-tz ζήτησε να αξιολογηθεί.
Αποφάσεις r-tz:

- **Νέα tools** (`Kind::Tool`, optional): **Protontricks**
  (`com.github.Matoking.protontricks`) και **Flatseal**
  (`com.github.tchx84.Flatseal`). Το Flatseal επειδή το slacker-flatpak μόνο
  δείχνει δικαιώματα· για βιβλιοθήκη Steam σε άλλο δίσκο ή για το
  Protontricks χρειάζεται κάτι που τα αλλάζει.
- **Νέο layer: vkBasalt** (`org.freedesktop.Platform.VulkanLayer.vkBasalt`,
  `ENABLE_VKBASALT=1 %command%`). Ίδια branches με το MangoHud.
- **Όχι** SteamTinkerLaunch και Boxtron: είναι extensions του Steam
  (`com.valvesoftware.Steam.Utility.*` / `CompatibilityTool.*`), όχι εφαρμογές,
  και τα εγκαθιστά ήδη το ProtonUp-Qt.
- Ο τίτλος «Vulkan layers: …» φτιάχνεται από τη λίστα `LAYERS`, όχι με το χέρι.
- **Κάθε γραμμή layer λέει για ποιον launcher είναι:** «MangoHud, for Steam
  (Platform 26.08)», με μια γραμμή εξήγησης από πάνω («A layer works only in the
  launchers whose runtime takes its branch… Install the one for the launcher you
  play with.»). Αφορμή: ο r-tz έβαλε το MangoHud 24.08, που ήταν για το GeForce
  NOW (runtime 24.08), και το Steam (26.08) δεν το έβλεπε.
- **Νέο πεδίο `GameApp::layers`:** true για τους launchers εκτός του GeForce
  NOW (τα παιχνίδια του τρέχουν στους servers της NVIDIA). Τα tools και το
  GeForce NOW δεν φέρνουν γραμμές layers. Αν ένα metadata δεν διαβάζεται,
  προσφέρονται όλα τα branches του Platform στο user, με το όνομα αυτού του
  launcher.
- Ελέγχθηκε στο σύστημα του r-tz: MangoHud 26.08 από τη γραμμή «for Steam» →
  `/usr/lib/extensions/vulkan/MangoHud` μέσα στο Steam. Η αφαίρεση layer γίνεται
  από το Installed (Show runtimes) και δούλεψε.
- **Γραμμές progress στο παράθυρο συναλλαγής: μένουν όπως είναι** (απόφαση
  r-tz). Με `FLATPAK_FANCY_OUTPUT=0` το flatpak γράφει κάθε ενημέρωση progress
  σε νέα γραμμή (`\r\n`, ελέγχθηκε με flatpak 1.14.6)· σε αργή σύνδεση γίνονται
  εκατοντάδες. Η πρόταση να κρατιέται μία γραμμή ανά βήμα απορρίφθηκε.
- Θέση r-tz: το αν τρέχει ένα παιχνίδι είναι δουλειά του Steam, του Proton, του
  οδηγού και του flatpak. Δική μας δουλειά είναι να εγκαθίστανται τα σωστά
  πράγματα με τις σωστές εντολές, και αυτό ελέγχθηκε.
- **NTSYNC στο «Your system»** (απόφαση r-tz, μετά από έρευνα σε Bazzite,
  CachyOS και τις οδηγίες του Steam Flatpak· δεν βρέθηκε άλλο εργαλείο που να
  στήνει gaming μόνο ως χρήστης με flatpak). Το Wine και το Proton
  χρησιμοποιούν το `/dev/ntsync`· το Steam Flatpak το βλέπει χωρίς override.
  Στο σύστημα του r-tz: `CONFIG_NTSYNC=m`, το module **δεν φορτώνεται μόνο
  του**, άρα κάθε χρήστης Slackware το χάνει. Μετά από `modprobe ntsync` η
  συσκευή είναι `crw-rw-rw-` και φαίνεται μέσα στο Steam (owner `nfsnobody`
  στο sandbox, κανονικό).
  - Γραμμή μόνο ανάγνωσης, optional, εκτός Next step: «ok», «not loaded» (με
    `modprobe ntsync` για μέχρι το reboot και
    `echo ntsync > /etc/modules-load.d/ntsync.conf` για πάντα, ως κείμενο), ή
    «check» αν υπάρχει αλλά δεν ανοίγει (παλιός kernel χωρίς 0666· χωρίς
    έτοιμη εντολή).
  - Το `gaming::Uinput` έγινε `gaming::DevNode`, κοινό για uinput και ntsync.
  - Οδηγίες σε man page (NOTES), wiki (νέα ενότητα «NT synchronization»), README.
- **Χειριστήρια** (απόφαση r-tz, «πλήρης οδηγός»). Ελέγχθηκε στο σύστημα του
  r-tz: το uaccess του elogind δουλεύει (`/dev/uinput` και το `event` του Xbox
  One με ACL `user:omen:rw-`). Το `70-uaccess.rules` δίνει uaccess σε
  `ID_INPUT_JOYSTICK`, όχι σε `hidraw` χειριστηρίων· τα `/dev/hidraw*` είναι
  `crw------- root`. Τα steam-devices δεν ήταν εγκατεστημένα. Άρα Xbox (xpad)
  εντάξει, PlayStation/Switch μόνο ως απλά gamepads για το Steam Input.
  - Νέα γραμμή στο «Your system»: «Valve's controller rules (steam-devices)»,
    ετικέτα «for PlayStation and Switch», «ok» ή «missing» (με σύνδεσμο και
    βήματα: `60-steam-input.rules` στο `/etc/udev/rules.d/`, `udevadm control
    --reload-rules`, `udevadm trigger`, ξανασύνδεση). Ο έλεγχος
    (`gaming::valve_controller_rules`) ψάχνει αρχείο `*steam-input*` ή με
    `"28de"` (όχι σε σχόλιο) στα `/etc/udev/rules.d`, `/lib/udev/rules.d`,
    `/usr/lib/udev/rules.d`. Με test.
  - Εκκρεμεί: δοκιμή με χειριστήριο PS4 (ο r-tz θα βρει ένα). Ελέγχει μόνο
    τις οδηγίες του wiki, όχι κώδικα· δεν κρατά το release.
- **Open** (απόφαση r-tz: «ο χρήστης πρέπει να βλέπει»). Αφορμή: η πρώτη
  εκκίνηση του Steam κατεβάζει ~424 MB χωρίς παράθυρο· ο r-tz πάτησε Open
  πολλές φορές και έτρεχαν πέντε Steam (`flatpak ps`).
  - Πριν ξεκινήσει: αν η εφαρμογή ξεκίνησε από εδώ και το `flatpak run` δεν
    τελείωσε, ή αν τη δείχνει το `flatpak ps --columns=application`
    (`commands::running`), **δεν** ξεκινά άλλη· διάλογος «… is already
    running», με `flatpak ps` και `flatpak kill ID` ως κείμενο.
  - Αλλιώς: toast 8 δευτερολέπτων «Starting …», που για το Steam λέει ότι την
    πρώτη φορά κατεβάζει την ενημέρωσή του (~400 MB) πριν δείξει παράθυρο.
  - Ελέγχθηκε στο sandbox με wrapper του flatpak (run που κρατά 40 s, ps):
    δεύτερο Open → διάλογος και ένα μόνο run· μετά το τέλος ξεκινά ξανά·
    αντίγραφο που ξεκίνησε αλλού (ps) → διάλογος.
- **Flathub Beta και αριθμημένη ερώτηση `[0-2]`:** δεν την προκαλεί. Τα
  runtimes του Beta έχουν άλλα branches (`26.08beta`, `6.11-beta`), και οι
  εντολές του Gaming δίνουν remote και branch ρητά (ελέγχθηκε στο σύστημα
  του r-tz). Το flatpak έφερε μόνο του `MangoHud 25.08` μαζί με το Prism,
  επειδή το MangoHud ήταν ήδη εγκατεστημένο σε άλλο branch.
- **Παιχνίδια μόνο για Windows** (απόφαση r-tz): μόνο στο wiki, νέα ενότητα
  «Windows games (Proton)», σύντομη· όχι στη man page (είναι ρυθμίσεις του
  Steam). Ελέγχθηκε (GamingOnLinux, Ιούνιος 2025): το Steam beta έβγαλε τον
  διακόπτη «Enable Steam Play for all other titles» και ανοίγει το Proton για
  όλα· το wiki λέει και τα δύο (νέο Steam: ανοιχτό· παλιό: ο διακόπτης).
  ProtonDB, anti-cheat, Proton-GE από ProtonPlus/ProtonUp-Qt, παραπομπή στο ntsync.
  Ελέγχθηκε επίσης στο σύστημα του r-tz: χειριστήριο Xbox One αναγνωρίζεται
  στο Steam χωρίς τα steam-devices.
- **Open, δεύτερη εκδοχή** (απόφαση r-tz, επιλογή β). Ο διάλογος «already
  running» εμπόδιζε να φέρει κανείς μπροστά ένα Steam κλεισμένο στο tray
  (το `flatpak run` σε Steam που τρέχει δείχνει το παράθυρό του· στο σύστημα
  του r-tz δύο instances, και τα δύο `Background`). Τώρα ο διάλογος έχει
  «Leave it» (προεπιλογή) και «Show it», που τρέχει `flatpak run` ξανά, με
  toast «Asked … again». Ελέγχθηκε στο sandbox (wrapper): Open, Open →
  διάλογος, Show it → δεύτερο run.
- **Εκκρεμότητες που έκλεισαν** (απόφαση r-tz: «και στις υπόλοιπες»):
  - **Updates, remote που δεν απάντησε:** `Checked` κρατά `failed` και
    `answered` ανά εγκατάσταση. Γραμμή «Could not ask: ΟΝΟΜΑ» με ετικέτα «not
    checked»· το «No updates found» γίνεται «… from the remotes that answered»,
    και δεν γράφεται καθόλου όταν κανένα remote της εγκατάστασης δεν απάντησε.
  - **Έλεγχος ενημερώσεων και μετά από** Refresh, διακόπτη remote (σελίδα
    Remotes) και Add/Enable της όψης Gaming (`run_steps`). Το Remove ήταν ήδη
    μέσα (`start`). Ελέγχθηκε στο sandbox (wrapper): Refresh → 3 νέα
    `remote-ls --updates`.
  - **Κάρτες Explore και zoom:** πλάτος, ύψος και εικονίδιο κάρτας επί
    `zoom::percent()/100`, στο bind· μια αλλαγή zoom ξαναγεμίζει το πλέγμα
    (`refilter`). Στο 100% pixel προς pixel ίδιο με πριν· στο 150% οι κάρτες
    μεγαλώνουν και χωράνε τα ονόματα.
  - **Αριθμημένη ερώτηση `[0-N]`:** `Prompt::Number` (`prompt_in`, με test από
    πραγματική έξοδο 1.14): λίστα «   N) όνομα» πάνω από «… (0 to abort)?
    [0-N]: ». Αν η λίστα δεν ταιριάζει ακριβώς με το N, μένει `Other` (μόνο
    Stop). Κουμπί για κάθε επιλογή και «None» (0)· το Stop πριν από yes
    απαντά 0. Ελέγχθηκε στο sandbox (δύο remotes στο ίδιο repo): επιλογή →
    ο πίνακας και το `[Y/n]`· None → «Cancelled», τίποτα δεν εγκαταστάθηκε.
- **Ελέγχθηκε στο σύστημα του r-tz** (build από τα τελευταία αρχεία): Open
  (Starting, already running, Show it από το tray· στο δεύτερο Open αμέσως
  μετά την εκκίνηση το Show it δεν φέρνει παράθυρο γιατί το Steam ακόμα
  ξεκινά, όπως λέει ο διάλογος), Your system (rules «missing», ntsync), γραμμές
  layers, Updates και Refresh, zoom στο 150% και 70%, διακόπτης remote, Add και
  Remove Flathub Beta με τον έλεγχο ενημερώσεων να ακολουθεί. Η σημείωση της
  σελίδας Remotes λέει πια ότι Flathub, Flathub Beta και GeForce NOW
  προστίθενται και αφαιρούνται από το Gaming.
- **Release:** κατά τον r-tz έτοιμο. Το NEWS του slacker-flatpak ξαναγράφτηκε
  και στοιχήθηκε (5 Δεκ).
