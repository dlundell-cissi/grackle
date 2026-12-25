# Installing the search daemon

Grackle's window needs `grackle-indexd`, which runs as root and keeps the index. These steps install it by hand. Run them in Grackle's folder.

## Beside Kestrel

`grackle-indexd` and `kestrel-indexd` share no files, sockets or settings, so they can run at the same time. But each keeps its own index of all disks, and follows every change to a file. With millions of files that is several hundred MB of memory for each, and both scan the disks when the computer starts.

If you only use Kestrel for its daemon, turn that off once Grackle's works (step 5). Kestrel's own file manager and `ks` can't search while it is off. Upgrading the Kestrel package doesn't turn it on again.

## Install

1. Build the daemon, as yourself:

   ```sh
   cargo build --release --locked -p grackle-indexd
   ```

2. Install the program, the systemd unit and the list of folders to leave out:

   ```sh
   sudo install -Dm755 target/release/grackle-indexd /usr/local/bin/grackle-indexd
   sudo install -Dm644 packaging/grackle-indexd.service /etc/systemd/system/grackle-indexd.service
   test -e /etc/grackle/excludes || sudo install -Dm644 packaging/excludes /etc/grackle/excludes
   ```

   Look through `/etc/grackle/excludes` before the first start. If you have changed `/etc/kestrel/excludes`, make the same changes here. Add the folder of every backup that keeps whole copies of the system, such as Timeshift's on another disk: the list only has `/timeshift`. A few dozen snapshots can make the index ten times as large. It then doesn't fit in the service's memory limit of 1 GB, and searches take so long that they seem to hang.

   If that has happened, add the folder, and remove the saved index so that it isn't loaded again:

   ```sh
   sudo systemctl stop grackle-indexd
   sudo rm -f /var/lib/grackle/index.bin
   sudo systemctl start grackle-indexd
   ```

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

   Then install the window, as described in [README.md](../README.md#installing). It only uses Grackle's daemon, not Kestrel's.

5. If you don't need Kestrel's daemon any more:

   ```sh
   sudo systemctl disable --now kestrel-indexd
   ```

   To turn it on again: `sudo systemctl enable --now kestrel-indexd`.

## Network shares

A share is indexed if its line in `/etc/fstab` has the option `x-grackle`. Kestrel's `x-kestrel` doesn't count, and a line can have both. After a change:

```sh
sudo systemctl daemon-reload
sudo systemctl reload grackle-indexd
```

## Upgrade

Build as in step 1. Then:

```sh
sudo install -Dm755 target/release/grackle-indexd /usr/local/bin/grackle-indexd
sudo install -Dm644 packaging/grackle-indexd.service /etc/systemd/system/grackle-indexd.service
sudo systemctl daemon-reload
sudo systemctl restart grackle-indexd
```

If the format of the saved index has changed, the daemon ignores the old one. Searches then say that it is still indexing until the first scan is done.

## Remove

```sh
sudo systemctl disable --now grackle-indexd
sudo rm /usr/local/bin/grackle-indexd /etc/systemd/system/grackle-indexd.service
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
