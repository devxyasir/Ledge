# Signing Ledge releases

Every release can be signed with [minisign](https://jedisct1.github.io/minisign/).
Once signing is on, the updater inside Ledge refuses any update that is not
signed with the key whose public half is built into the program. A refused
update is not installed; the old version keeps running and the user sees one
message: "The update is not signed correctly, so it was not installed".

Until the public key is pasted into the code (step 4), signing is off and
the updater checks only the SHA-256 sum GitHub keeps, as before. Do the
steps in order: secrets first, public key second, so no release is ever
published that running copies would refuse.

The private key is yours alone. Never commit it, never paste it into chat,
an issue, or a pull request, and never print it. The only places it goes are
your own offline backup and the GitHub secret in step 3.

## 1. Install minisign on Windows

Either of these works:

- With winget, in PowerShell:

  ```
  winget install jedisct1.minisign
  ```

- Or download `minisign-0.11-win64.zip` from
  <https://github.com/jedisct1/minisign/releases> and unzip it somewhere,
  for example `C:\tools\minisign`. Then use the full path to `minisign.exe`
  in the commands below.

Check it runs:

```
minisign -v
```

## 2. Make the key pair

In a folder that is **not** inside the Ledge repository (so the private key
can never be committed by accident), for example `C:\Users\<you>\ledge-keys`:

```
minisign -G -p ledge.pub -s ledge.key
```

It asks for a password twice. Use a strong one you will not lose; it becomes
the `MINISIGN_PASSWORD` secret in step 3. This makes two files:

- `ledge.pub` — the public key. Safe to share; it goes into the code.
- `ledge.key` — the private key, locked with your password. Keep it offline:
  copy it to a USB stick or another safe place that is not this computer, and
  keep the password somewhere separate from the key file (a password
  manager). If both are lost, see "If the key is lost" below.

`ledge.pub` looks like this:

```
untrusted comment: minisign public key ABCDEF0123456789
RWS... (one long base64 line)
```

## 3. Add the two GitHub secrets

In the repository on GitHub:

**Settings → Secrets and variables → Actions → New repository secret**

Add both secrets, with exactly these names:

1. `MINISIGN_SECRET_KEY` — the whole contents of `ledge.key` (both lines:
   the `untrusted comment:` line and the base64 line). Open the file in a
   text editor, select all, copy, paste as the secret value.
2. `MINISIGN_PASSWORD` — the password you set in step 2.

The release workflow (`.github/workflows/release.yml`) reads exactly these
two names. The private key exists only inside the workflow run; it is
written to a temporary file, used to sign, and deleted before the release
is published.

## 4. Put the public key into the code

Open `crates/core/src/release.rs`, line 17:

```rust
pub const MINISIGN_PUBLIC_KEY: &str = "";
```

Paste the **second line** of `ledge.pub` (the base64 line, starting with
`RW`) between the quotes:

```rust
pub const MINISIGN_PUBLIC_KEY: &str = "RW...";
```

That one change switches signing on. From the next release, every running
copy with this key built in requires a valid signature. Commit this change
(the public key is safe to commit) together with the version bump in step 5.

Note the order of trust: copies already running *without* the key still
accept unsigned updates. The first signed release is the one that carries
the key to them; after they update to it, unsigned or wrongly signed
releases are refused. That is why steps 3 and 4 must both be done before
that release is tagged.

## 5. Bump the version and tag

1. Raise `version` in the workspace `Cargo.toml` (for example `0.5.2`).
2. Add a matching `## 0.5.2` section at the top of `CHANGELOG.md`. The
   workflow refuses to publish if the tag, the version, and the changelog
   do not agree.
3. Commit, push, then tag and push the tag:

   ```
   git tag v0.5.2
   git push origin main v0.5.2
   ```

The workflow builds `ledge.exe`, signs it as `ledge.exe.minisig`, checks
the signature against the embedded public key (so a secret that does not
match the code fails the build instead of publishing a release nobody can
install), and publishes both files. If the public key is embedded but the
secret is missing, the workflow fails on purpose rather than publishing an
unsigned release.

## 6. Check the release

On the release page
(<https://github.com/devxyasir/Ledge/releases>) the newest release must
list both assets:

- `ledge.exe`
- `ledge.exe.minisig`

You can also check the signature yourself, with the public key from step 2:

```
minisign -V -p ledge.pub -m ledge.exe -x ledge.exe.minisig
```

It must answer `Signature and comment signature verified`.

## 7. Test the upgrade

1. Install the previous version and let it find the new one (Settings →
   About → Check now, or wait for the automatic look). Update. It should
   install and restart into the new version.
2. To see a refusal: in a test copy of the repository, publish a release
   with the `.minisig` asset removed or replaced, and let a copy with the
   key built in try to update. It must refuse with "The update is not
   signed correctly, so it was not installed" and keep running the old
   version. Do not do this on the real repository's latest release.

## If the key is lost, or leaks

- **Lost key or password:** you can no longer sign releases that current
  copies accept. Make a new key pair (step 2), replace both secrets
  (step 3), and put the new public key in the code (step 4). But copies
  already running still carry the old key and will refuse the new signed
  releases, so those users must download the new version by hand once.
  Keeping the offline backup from step 2 avoids this.
- **Leaked private key:** anyone with it can sign a fake update that
  running copies accept. Treat it as lost, rotate as above at once, and
  tell users to download the new version by hand. Changing the GitHub
  secret alone is not enough, because the public key in running copies is
  what decides.
- **Rotation on purpose** works the same way as recovery: new key pair,
  new secrets, new public key in the code, and one manual download for
  existing users. There is no overlap period, because the program carries
  exactly one key.
