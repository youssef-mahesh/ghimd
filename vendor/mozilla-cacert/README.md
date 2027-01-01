# Mozilla's CA certificates, as a PEM bundle

`cacert.pem` is curl's extraction of Mozilla's root certificate list
(https://curl.se/ca/cacert.pem), fetched on 1 January 2027.

- Certificate data from Mozilla as of: Thu Dec 3 04:12:02 2026 GMT
- 113 certificates
- SHA-256 of the file as fetched: e356a5219f234da64b8589947e3a6f1ed9fc0906358c8d354d804bf3c0ff2f12
  (the bundle's own header states 6d177e33ab54b338edfee24dc3868585833636716a320a725137ab4a15927292,
  which is the hash mk-ca-bundle.pl computes over the certificate text without the
  `##` header comment block; this file is the whole downloaded file, header included,
  which is why the two numbers differ. Both are recorded rather than one replacing
  the other.)
- Conversion done upstream with mk-ca-bundle.pl 1.35, from
  `security/nss/lib/ckfw/builtins/certdata.txt` in Mozilla's tree.

## Licence

The file's own header says: "This file is subject to the terms of the Mozilla
Public License 2.0. https://mozilla.org/MPL/2.0/". The header travels with the
file, unmodified, which is what MPL-2.0 asks of a file it covers.

That is not one of the licences this project's code is held to (MIT, Apache-2.0,
BSD, 0BSD). It is here as data, on the same footing as the IBM Plex font in
`ghimd`'s assets, which is OFL and has been in the tree since the first frame:
the code is permissive, and a data file that carries its own notice carries it
unchanged. If that reading is wrong, the file is one `rm` away and the anchor
store becomes a build input supplied at boot instead of a vendored file - the
parser does not care where the bytes come from.

Nothing in this directory is modified from what was downloaded.
