# Installing Grackle

Grackle is a window, `grackle`, and a search daemon, `grackle-indexd`, which runs as root and keeps the index. On Arch Linux and systems based on it, such as CachyOS, a [package](#arch-package) installs both under `/usr`. On others, install them [by hand](#by-hand) under `/usr/local`. Run all commands in Grackle's folder.

## Arch package

1. Build it, as yourself:

   ```sh
   scripts/build-arch-package.sh
   ```

   It builds the folder as it is, also with changes that aren't committed; the version then ends in `.changed`. The package is in `target/release/arch/`. Arguments go to `makepkg`: with `-s` it installs what is missing for the build, and with `-i` it installs the package when it is done. If `namcap` is installed, the script then looks for mistakes in the package with it, and shows what it finds; otherwise it says that `namcap` is missing. It runs on any x86-64 processor, also if `makepkg.conf` says `native`.

2. If Grackle was installed by hand before, [remove that](#from-an-installation-by-hand-to-the-package) first.

3. Install it, with the command that the script ends with:

   ```sh
   sudo pacman -U target/release/arch/grackle-*.pkg.tar.zst
   ```

4. Look through `/etc/grackle/excludes`, as described [below](#folders-to-leave-out). Then start the daemon, now and at every start of the computer:

   ```sh
   sudo systemctl enable --now grackle-indexd
   ```

To upgrade, build and install again. The daemon is restarted if it runs, and pacman keeps your changes to `/etc/grackle/excludes`. Close Grackle's windows and open them again.

To remove it: `sudo pacman -R grackle`. That also stops the daemon. `sudo rm -r /var/lib/grackle` then deletes the saved index, which has the names of all users' files. If you changed the excludes, pacman keeps them as `/etc/grackle/excludes.pacsave`.

### From an installation by hand to the package

The files in `/etc/systemd/system` and `/usr/local/bin` are used before those of the package, so an old daemon would go on running. Remove them, but leave `/etc/grackle` and `/var/lib/grackle`:

```sh
sudo systemctl disable --now grackle-indexd
sudo rm -f /etc/systemd/system/grackle-indexd.service /usr/local/bin/grackle-indexd /usr/local/bin/grackle
sudo systemctl daemon-reload
```

If the window was installed for your user only, remove that too:

```sh
cargo uninstall grackle
rm -f ~/.local/share/applications/se.cissikatt.grackle.desktop
rm -f ~/.local/share/icons/hicolor/*/apps/se.cissikatt.grackle.*
```

An `/etc/grackle/excludes` that is there already stays as it is. If it differs from the package's, pacman saves its own beside it, as `excludes.pacnew`.

## Beside Kestrel

`grackle-indexd` and `kestrel-indexd` share no files, sockets or settings, so they can run at the same time. But each keeps its own index of all disks, and follows every change to a file. With millions of files that is several hundred MB of memory for each, and both scan the disks when the computer starts.

If you only use Kestrel for its daemon, turn that off once Grackle's works:

```sh
sudo systemctl disable --now kestrel-indexd
```

To turn it on again: `sudo systemctl enable --now kestrel-indexd`. Kestrel's own file manager and `ks` can't search while it is off. Upgrading the Kestrel package doesn't turn it on again.

## By hand

1. Build both programs, as yourself:

   ```sh
   cargo build --release --locked -p grackle -p grackle-indexd
   ```

2. Install them, the systemd unit and the list of folders to leave out:

   ```sh
   sudo install -Dm755 -t /usr/local/bin target/release/grackle target/release/grackle-indexd
   sudo install -Dm644 packaging/grackle-indexd.service /etc/systemd/system/grackle-indexd.service
   test -e /etc/grackle/excludes || sudo install -Dm644 packaging/excludes /etc/grackle/excludes
   ```

   Look through `/etc/grackle/excludes` before the first start, as described [below](#folders-to-leave-out).

3. Start it, now and at every start of the computer:

   ```sh
   sudo systemctl daemon-reload
   sudo systemctl enable --now grackle-indexd
   ```

4. Check that it runs. The log says `indexed … entries` when the first scan is done:

   ```sh
   systemctl status grackle-indexd
   journalctl -u grackle-indexd -b
   ```

5. Put the window in the application menu, with its icon:

   ```sh
   sudo install -Dm644 -t /usr/local/share/applications packaging/se.cissikatt.grackle.desktop
   sudo mkdir -p /usr/local/share/icons
   sudo cp -r --no-preserve=mode,ownership packaging/icons/hicolor /usr/local/share/icons/
   ```

   The window's `app_id`, the `.desktop` file and the icon share the name `se.cissikatt.grackle`. The desktop finds the icon of the window by that.

## Folders to leave out

The daemon leaves out the folders that are listed in `/etc/grackle/excludes`. If you have changed `/etc/kestrel/excludes`, make the same changes here. Add the folder of every backup that keeps whole copies of the system, such as Timeshift's on another disk: the list only has `/timeshift`. A few dozen snapshots can make the index ten times as large. It then doesn't fit in the service's memory limit of 1 GB, and searches take so long that they seem to hang.

If that has happened, add the folder, and remove the saved index so that it isn't loaded again:

```sh
sudo systemctl stop grackle-indexd
sudo rm -f /var/lib/grackle/index.bin
sudo systemctl start grackle-indexd
```

## Network shares

A share is indexed if its line in `/etc/fstab` has the option `x-grackle`. Kestrel's `x-kestrel` doesn't count, and a line can have both. After a change:

```sh
sudo systemctl daemon-reload
sudo systemctl reload grackle-indexd
```

## Upgrade by hand

For an installation by hand; for the package, see [above](#arch-package). Build as in step 1. Then:

```sh
sudo install -Dm755 -t /usr/local/bin target/release/grackle target/release/grackle-indexd
sudo install -Dm644 packaging/grackle-indexd.service /etc/systemd/system/grackle-indexd.service
sudo systemctl daemon-reload
sudo systemctl restart grackle-indexd
```

If the format of the saved index has changed, the daemon ignores the old one. Searches then say that it is still indexing until the first scan is done.

## Remove by hand

```sh
sudo systemctl disable --now grackle-indexd
sudo rm /usr/local/bin/grackle /usr/local/bin/grackle-indexd /etc/systemd/system/grackle-indexd.service
sudo rm /usr/local/share/applications/se.cissikatt.grackle.desktop /usr/local/share/icons/hicolor/*/apps/se.cissikatt.grackle.*
sudo rm -r /var/lib/grackle /etc/grackle
sudo systemctl daemon-reload
```

`/var/lib/grackle` holds the saved index, with the names of all users' files. `/etc/grackle` holds your excludes.

## What the service may do

The unit keeps the limits of Kestrel's, but allows more threads and has one more capability, `CAP_KILL`. It sees the system read-only, has no network, can't gain new privileges, and has five capabilities:

| Capability | For |
|---|---|
| `CAP_SYS_ADMIN` | following changes on whole file systems (fanotify) |
| `CAP_DAC_READ_SEARCH` | listing every folder |
| `CAP_SETUID`, `CAP_SETGID` | starting the helper that reads files for `content:`; it becomes the user who searches, and has no capabilities |
| `CAP_KILL` | ending that helper when a search is done or cancelled. Being root isn't enough, because the helper isn't root's |

Any local user can connect to `/run/grackle/sock`, and only gets files that they could have found themselves.
