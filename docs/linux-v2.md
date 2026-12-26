# Linux package signing and fresh installations

Bardwidth's original package signing key is unavailable. The v2 feed has a separate OpenPGP identity. Anyone who trusts the old key must decide independently whether to trust the new one.

| Feed | Primary fingerprint | Purpose |
| --- | --- | --- |
| [packages](https://raw.githubusercontent.com/HaytamElbouhmidi/Bardwidth/packages/version.txt) | `7D3115D8C32C295E797A1089913D52A2451D1D12` | Original feed, frozen at 0.9.0 |
| [packages-v2](https://raw.githubusercontent.com/HaytamElbouhmidi/Bardwidth/packages-v2/version.txt) | `3E2C2775ACAE767A7E5443103AA8E96A0330774F` | New installations only |

The [v2 public key](../linux/bardwidth-v2.asc) includes signing subkey `85A3CC6E7E8B32949B9D0621B8DDF60117CDAEB0`. An existing installation receives no automatic key change. Leave the original feed, signing key and configuration intact. To run a newer release under your own Linux account, use the [portable installation and package launcher instructions](../README.md#linux-setup). The v2 installer stops if it detects existing Bardwidth package files or repository entries. It does not migrate them.

## Check the feed without installing

Use Bash, curl and GnuPG. Work from a reviewed copy of [install-v2.sh](../linux/install-v2.sh) in the official source repository. Compare the complete primary fingerprint with one you have independently confirmed with the maintainer before adding a trusted key. Stop if you cannot confirm the fingerprint.

From the source root, choose the appropriate check. These commands use a temporary keyring and require no administrator access.

```bash
bash linux/install-v2.sh --check apt
bash linux/install-v2.sh --check dnf
bash linux/install-v2.sh --check pacman
```

The check validates the key fingerprint, signed version, current stable release and selected repository metadata. If the feed is unpublished, stale or missing a valid signature, use the portable download. A successful check does not exercise package installation or updates.

## Install on a fresh system

The installer targets x86-64 Linux with glibc 2.35 or newer. Review the relevant changes below before proceeding. For a first deployment, test in a disposable Linux environment.

* Debian and Ubuntu use a [dedicated APT keyring](https://manpages.debian.org/bookworm/apt/apt-secure.8.en.html) at `/etc/apt/keyrings/bardwidth-v2.gpg`. The `bardwidth-v2.sources` file selects that key and the `bardwidth-v2` preference limits the Bardwidth origin to the player.
* Fedora uses the `bardwidth-v2` [DNF repository](https://dnf.readthedocs.io/en/latest/conf_ref.html) with package and metadata signature checks. Only `bardwidth` is included. Check the fingerprint when accepting key import. The RPM package key enters the system keyring.
* Arch and compatible desktops use the `bardwidth-v2` [pacman repository](https://man.archlinux.org/man/pacman.conf.5.en). Installing adds and locally signs the key in the system pacman keyring, appends one include to `/etc/pacman.conf` and requests a full system upgrade alongside installation. Both packages and databases require trusted signatures.

Run as your normal user only after verifying the fingerprint and reviewing the script. The installer asks for `sudo` access after checking the feed.

```bash
bash linux/install-v2.sh --install 3E2C2775ACAE767A7E5443103AA8E96A0330774F
```

Review your package manager's transaction before accepting. If you cancel or a package operation fails, the new repository configuration or key may already be installed. Inspect those changes before trying again. For future updates use the system package manager. Never turn off signature checks.
