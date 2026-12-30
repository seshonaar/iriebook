# Generated book freshness

The book detail toolbar lists generated EPUB, PDF, and AZW3 artifacts under
`yard/`. Each link carries a freshness state so an old build lying around is
visible instead of looking equivalent to the latest one.

Freshness hashing runs on a background blocking worker when book details load.
The detail panel opens immediately and applies output statuses when the check
finishes, so hashing never blocks the UI.

## States

- **Fresh**: the artifact matches the current build inputs and its own recorded
  bytes. The link keeps the normal link color; its tooltip shows **Up to date**
  and the build time. For EPUB, the comparison uses the canonical publication
  archive payload, so opening a book in a reader that adds its own metadata
  (such as Calibre's `META-INF/calibre_bookmarks.txt`) does not mark it modified.
- **Outdated**: at least one input changed after the build, or the output file
  was replaced/modified. The link is amber/orange with a small warning icon;
  the tooltip lists every reason and the build time.
- **Unknown**: no valid build record exists, such as an artifact generated
  before this feature or a corrupted/unsupported stamp. The link is muted with a
  small help icon and the tooltip asks for a rebuild to verify.

States are computed per link, so an EPUB can be fresh while a profile PDF is
outdated.

## Freshness inputs

Freshness compares content hashes, never file timestamps and never Git
revision. A build stamp stores the SHA-256 fingerprint of:

- manuscript text
- effective metadata, publication identity, and resolved language selection
- `cover.jpg` plus the **Embed cover** option
- `content-images.yaml` and every regular file under `images/`
- effective replacement rules from `config.json`
- `copyright.txt`
- the selected profile's effective PDF profile document
- the generator identity
- the generated output file's bytes and SHA-256, plus for EPUB a canonical
  SHA-256 over the publication archive members

EPUB publication payload fingerprints hash each member's name and uncompressed
bytes in sorted order, ignoring directory entries and the reader-only
`META-INF/calibre_bookmarks.txt` file that Calibre's ebook viewer adds for
reading positions. Reordering, recompressing, or adding that reader metadata
does not mark the EPUB outdated; changing any publication member still does.
Stamps written before this payload field existed remain valid and compare the
raw output bytes, so an EPUB already modified before its stamp is updated needs
one rebuild to record the payload fingerprint.

The PDF profile only affects PDF artifacts; changing it leaves EPUB and AZW3
fresh. Changing the cover file only affects outputs when cover embedding is on
for both the recorded and current build; changing the **Embed cover** setting
itself always makes the artifact outdated. The Git revision is not stored or
compared, even though copyright pages may print a revision line; that line
alone does not mark an artifact outdated.

## Stamps

After a successful generated artifact is written, the publication manager
writes a hidden sidecar beside it:

```
yard/.<artifact filename>.iriebook-build.json
```

The stamp is schema-versioned and records the input snapshot, the build
timestamp, and the output fingerprint. EPUB stamps also record the canonical
publication payload fingerprint as an optional field; older stamps without it
still compare raw output bytes. Missing, corrupt, or unsupported stamps produce
**Unknown**. A stamp write failure is reported in publication command output and
does not fail a publication that already wrote its artifact.
