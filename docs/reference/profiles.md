# What belongs to an application?

Agreed direction. The workflow below is a proposal. The current engine test uses a private chert saves image. It still mixes settings and progress in one directory.

A gem carries what its publisher ships. A profile carries what one user wants to keep. A scope tells the running program what it may use.

| Example | Owner | When the gem goes away |
| --- | --- | --- |
| Engine, stock maps and default settings | Gem | Travel with the gem |
| Saved games, preferences and enabled mods | User profile | Keep until explicitly deleted |
| A map you made and exported | User document | Remains wherever you saved it |
| Shader cache and thumbnails | Disposable cache | Safe to reclaim |
| Grants, secrets and update preferences | Host or user policy | Never import as authority from the gem |

A profile belongs to a user and an application identity. Moving the file or changing update repositories should preserve that relationship. A matching filename alone must never unlock another program’s saves. Offer a fresh profile or an explicit import for an unknown publisher or modified copy. Keep grants outside backups of ordinary application data.

Use one private directory per profile. Start with settings and data inside it and a separate disposable cache. Give legacy software a single private writable directory until it can distinguish the two. Let a user reset settings, export data or remove the profile separately. If an older version cannot read newer saves, offer a separate profile before rolling back.

| Host | Proposed placement |
| --- | --- |
| Native quartz | A private directory capability in the user's storage |
| Linux framework | One quartz profile root under XDG data, with caches under XDG cache |
| Fedora edition | Same framework layout. Fedora owns base packages, drivers and host services |

Third-party applications targeting quartz follow the same rules regardless of source. A tool that needs to install a system service requires a separate owner-approved system change. Existing host applications keep their host conventions. The framework has no authority to reorganize them.

## Try a profile

New large profiles verify data as you read it. Export reads all live files, so a successful export also checks their sectors. If the latest index is intact but a file fails verification, try `runner profile recover saves.img previous.profile`. This exports the preceding valid revision to a fresh file, leaving the source unchanged. Recovery can fail if later writes reused those sectors. Keep independent backups.

Build the Linux CLI in the quartz checkout with `cargo run --offline -- archive`. Run the following in a private directory with new output names, setting `runner` to the absolute path of `target/proof/runner`.

```sh
"$runner" profile init everyday.img settings data
"$runner" profile export everyday.img everyday.profile
"$runner" gem contents everyday.profile
"$runner" profile import everyday.profile experiment.img
```

The active backing file is a writable chert volume. The application sees a directory. The exported file is an ordinary uncompressed chert snapshot. The CLI accepts a small or large indexed image for export and creates a fresh large image on import. Close any VM first. Linux takes the same exclusive lock for launch and export. Creation, export and import refuse existing destinations. Use a local filesystem supporting hard links for publication.

A backup contains all app-written files. OpenArena, for example, stores a `qkey` identifier alongside its configuration. Treat the archive as private. Quartz does not add the account's grants or credential store. The preview uses explicit paths and trusted local applications. Automatic association of publisher identities with profiles is still a design goal.

## Take a game to another machine

Imagine you keep two copies of OpenArena progress, one for everyday play and one for trying mods. Both use the same gem. Each launch gets only the selected profile directory.

An active profile is an ordinary writable directory. A portable `OpenArena.profile` is a snapshot made with the same uncompressed [chert archive](gems.md) used for gems. Editing the live directory never changes an earlier export.

1. Close the game. Take exclusive access while copying so the game cannot change half the files during export.
2. Pack the directory and publish the finished file atomically. Leave the original intact.
3. On the destination, select the game and import into a fresh private directory. Validate the archive and enforce local storage limits before publishing. An interrupted import leaves the current profile alone.
4. Give the copy a fresh local identity. Choose it for the next launch. Ask separately for access to documents, the network or devices.

Importing a profile never starts a program. Treat a shared profile as untrusted. Mods and scripts can run when the game loads them. Start with your own backups. Review contents before sharing because applications can write personal information into ordinary files.

## What travels?

Only application-owned files travel. A program can keep settings and saves separately or retain its existing layout. The framework cannot reliably reset settings alone when both share a file. A profile can contain a remembered document name, but the user must grant access to the actual document on the destination.

The protected local record associates the account, application identity and selected directory. Its local ID, grants and credentials stay on that machine. The host supplies caches separately. Update preferences stay with the installation. An internal filename, a publisher label or a copied profile ID cannot grant access.

## Optional conventions

Applications choose their layout. A profile with one file is valid. Copying, exporting and restoring the entire profile must preserve all supported entries, including unfamiliar ones.

### Proposal for the first convention

Give one directory a shared meaning. An application may declare that it can start with `settings/` missing and recreate defaults without losing progress or user work. Use the existing application contract for this opt-in. A directory name alone makes no promise.

| Entry | What quartz can do |
| --- | --- |
| Declared `settings/` | Offer a reversible reset while the profile is idle |
| `data/`, `saves/`, `mods/` or any other entry | Preserve it without interpreting it |
| No declaration | Offer whole-profile operations only |

For a reset, make a fresh copy without the declared settings directory. Open the copy and keep the original available until the owner decides which to keep. If copying fails, leave the original selected. Use the application version being launched to check support. Never trust a declaration supplied by an imported profile.

For example, a game might store key bindings in `settings/controls.cfg` and progress in `saves/campaign`. Resetting controls to defaults along with the other settings should leave the campaign playable. A game that mixes progress and preferences in one file should keep its existing layout and skip the declaration. The current OpenArena test belongs in this second category until separate reset behavior is verified.

Keep disposable caches outside the portable directory. Do not strip a directory named `cache/` from a legacy profile. Its contents may be essential.

## One profile, several directory bindings

The user picks one profile. The launcher supplies the directories the application needs from that profile. Each binding is an ordinary directory capability with a local name and access rights. The application does not need to know the host path or which disk holds the directory.

### Proposed defaults

| Local name | Backing storage | Lifetime |
| --- | --- | --- |
| `profile` | Entire private directory for a legacy application | Travels with the profile |
| `settings` | Settings directory in the selected profile | Travels with the profile |
| `data` | Durable application data in the same profile | Travels with the profile |
| `cache` | Separate storage for this account, app and profile | May disappear between runs |
| `temp` | Fresh private storage for one session | Discard on session exit |

Choose either the whole profile or selected persistent directories. Both forms can request disposable storage. Do not grant a writable parent alongside a restricted child. A process with write access to the parent could bypass the restriction. If a required binding is unavailable, refuse the launch. Never substitute a broader directory.

For example, a game can read settings and write saves. A replay viewer can read the same saves without access to settings. A separate settings editor can write preferences without access to saves. These are different scopes over one profile. An imported profile cannot request any of those grants.

Binding a directory answers who can access it. Resetting it requires a separate promise that its contents can be regenerated. Export copies the complete persistent directory even when the last session saw only a subtree.

### First check

Use a test profile with sibling directories named `settings` and `data`. Bind the first read-only and the second writable. Verify that the app can save progress, cannot change settings and cannot reach the parent. Repeat after export and import under a different account with fresh grants.

The current launcher accepts one editable directory in a scope. Start with that constraint. If a program needs to edit both settings and data, the whole-profile form remains available when explicitly authorized. Support for multiple writable subdirectories should preserve one commit for the profile and reject overlapping grants.

## First implementation

Allow one writable session per profile. A second session can use a temporary directory or a separate copy. Keep the previous profile when testing an incompatible upgrade. Treat import as copy, with no automatic merge or synchronization. Removing a gem leaves the profile available for explicit export or deletion.

The first acceptance test uses two accounts and one gem. Export a save from the first account, import a copy into the second and change it. Verify that the first save is unchanged, no grants crossed accounts, and an interrupted import leaves both existing profiles usable.
