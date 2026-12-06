# Security and privacy

13 tools.

- [`decrypt-text`](#decrypt-text): Decrypt Base64 produced by encrypt-text or encrypt-file back into text
- [`encrypt-text`](#encrypt-text): Encrypt text with a password (AES-256-GCM, Argon2id) into Base64 that decrypt-text reverses
- [`exif-remover`](#exif-remover): Strip GPS location, camera serials and all other EXIF/XMP metadata from photos losslessly before sharing them
- [`exif-viewer`](#exif-viewer): Read every EXIF field in a photo and flag privacy-sensitive ones such as GPS location and serial numbers
- [`hash-generator`](#hash-generator): Hash text with MD5, SHA-1, SHA-2, SHA-3, BLAKE3 or CRC32, or compute an HMAC with a key
- [`key-pair-generator`](#key-pair-generator): Generate Ed25519, ECDSA P-256 or RSA key pairs as OpenSSH, PEM (PKCS#8 and SPKI) or JWK; private keys are written with owner-only permissions
- [`passphrase-generator`](#passphrase-generator): Generate Diceware passphrases from the EFF large or short word list
- [`password-generator`](#password-generator): Generate strong random passwords from chosen character sets, with their entropy
- [`password-strength`](#password-strength): Rate a password with zxcvbn: score 0 to 4, estimated guesses, crack times and advice
- [`pin-generator`](#pin-generator): Generate random numeric PINs, optionally avoiding repeated and sequential digits
- [`secret-generator`](#secret-generator): Generate cryptographically random secrets and API keys as hex, Base64 or Base64URL
- [`text-redact`](#text-redact): Mask emails, phone numbers, card numbers, IPs, URLs and custom words in text
- [`totp-generator`](#totp-generator): Show the current TOTP two-factor code from a Base32 secret or otpauth:// URI, or create a new secret

## decrypt-text

Decrypt Base64 produced by encrypt-text or encrypt-file back into text

```bash
kimoyo decrypt-text "..." --password "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The Base64 encrypted text |
| `password` or `password_file` | text, 1 to 1024 characters | yes |  | Password the data was encrypted with; a trailing newline is ignored |

## encrypt-text

Encrypt text with a password (AES-256-GCM, Argon2id) into Base64 that decrypt-text reverses

```bash
kimoyo encrypt-text "..." --password "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The text to encrypt |
| `password` or `password_file` | text, 8 to 1024 characters | yes |  | Password to encrypt with, 8 to 1024 characters; a trailing newline is ignored |

## exif-remover

Strip GPS location, camera serials and all other EXIF/XMP metadata from photos losslessly before sharing them

```bash
kimoyo exif-remover <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | One or more image files |
| `strip_icc` | boolean | no | `false` | Also remove the embedded color profile (colors may shift slightly) |
| `strip_orientation` | boolean | no | `false` | Also drop the orientation tag, which is otherwise kept so photos stay upright |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |

Writes files.

## exif-viewer

Read every EXIF field in a photo and flag privacy-sensitive ones such as GPS location and serial numbers

```bash
kimoyo exif-viewer <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Image file |

## hash-generator

Hash text with MD5, SHA-1, SHA-2, SHA-3, BLAKE3 or CRC32, or compute an HMAC with a key

```bash
kimoyo hash-generator "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The text to hash (as UTF-8 bytes) |
| `algorithm` | one of: md5, sha1, sha224, sha256, sha384, sha512, sha3-256, sha3-384, sha3-512, blake3, crc32, all | no | `all` | Hash algorithm, or all of them |
| `key` | text, 1 to 1024 characters | no |  | Secret key: computes an HMAC instead of a plain hash |
| `key_encoding` | one of: utf8, hex, base64 | no | `utf8` | How the key is written |
| `encoding` | one of: hex, base64 | no | `hex` | Digest encoding |

## key-pair-generator

Generate Ed25519, ECDSA P-256 or RSA key pairs as OpenSSH, PEM (PKCS#8 and SPKI) or JWK; private keys are written with owner-only permissions

```bash
kimoyo key-pair-generator
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `type` | one of: ed25519, ecdsa-p256, rsa-2048, rsa-3072, rsa-4096 | no | `ed25519` | Key algorithm and size |
| `format` | one of: openssh, pem, jwk | no | `openssh` | Key file format |
| `comment` | text, 1 to 200 characters | no |  | Comment stored in OpenSSH keys, such as an email address |
| `print_private` | boolean | no | `false` | Print both keys instead of writing files (the private key is shown on screen) |
| `output` | output path | no |  | Private key file, or a folder; the public key goes next to it with .pub |

Writes files.

Aliases: `ssh-key-generator`, `rsa-key-generator`, `ed25519-key-generator`.

## passphrase-generator

Generate Diceware passphrases from the EFF large or short word list

```bash
kimoyo passphrase-generator
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `words` | integer, 3 to 32 | no | `6` | Words per passphrase |
| `count` | integer, 1 to 100 | no | `1` | How many passphrases to generate |
| `wordlist` | one of: large, short | no | `large` | EFF list: large (7776 words) or short (1296 words) |
| `separator` | text, 0 to 5 characters | no | `-` | Text between words |
| `capitalize` | one of: none, first, all, random | no | `none` | Capitalization |
| `digits` | integer, 0 to 10 | no | `0` | Random digits added as one more group |

Aliases: `diceware`.

## password-generator

Generate strong random passwords from chosen character sets, with their entropy

```bash
kimoyo password-generator
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `length` | integer, 4 to 1024 | no | `20` | Characters per password |
| `count` | integer, 1 to 1000 | no | `1` | How many passwords to generate |
| `no_lowercase` | boolean | no | `false` | Leave out lowercase letters |
| `no_uppercase` | boolean | no | `false` | Leave out uppercase letters |
| `no_digits` | boolean | no | `false` | Leave out digits |
| `no_symbols` | boolean | no | `false` | Leave out symbols |
| `exclude_ambiguous` | boolean | no | `false` | Leave out look-alike characters such as I, l, 1, O and 0 |
| `symbols` | text, 1 to 100 characters | no |  | Custom symbol set to use instead of the default |
| `exclude` | text, 1 to 200 characters | no |  | Extra characters never to use |

Aliases: `random-password`, `strong-password-generator`.

## password-strength

Rate a password with zxcvbn: score 0 to 4, estimated guesses, crack times and advice

```bash
kimoyo password-strength --password "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `password` | text, 1 to 256 characters | yes |  | The password to rate; it is never stored or echoed |
| `user_inputs` | list of 0 to 100 strings | no | `[]` | Words tied to the user, such as their name or email, that make a password weaker |

Aliases: `password-checker`.

## pin-generator

Generate random numeric PINs, optionally avoiding repeated and sequential digits

```bash
kimoyo pin-generator
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `length` | integer, 3 to 32 | no | `6` | Digits per PIN |
| `count` | integer, 1 to 1000 | no | `1` | How many PINs to generate |
| `avoid_weak` | boolean | no | `false` | Reject PINs made of one repeated digit or a straight sequence such as 1234 |

## secret-generator

Generate cryptographically random secrets and API keys as hex, Base64 or Base64URL

```bash
kimoyo secret-generator
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `bytes` | integer, 1 to 1024 | no | `32` | Random bytes per secret |
| `encoding` | one of: hex, base64, base64url | no | `hex` | Output encoding |
| `count` | integer, 1 to 100 | no | `1` | How many secrets to generate |

Aliases: `random-hex`, `random-base64`, `api-key-generator`.

## text-redact

Mask emails, phone numbers, card numbers, IPs, URLs and custom words in text

Redact a file:

```bash
kimoyo text-redact --text-file notes.txt
```

Redact names:

```bash
kimoyo text-redact 'Ask Ada or Linus' --words Ada Linus --mask '***'
```

Over MCP (`run_tool`):

```json
{
  "name": "text-redact",
  "arguments": {
    "text_file": "notes.txt"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |
| `kinds` | list of 1 to 10000 strings | no | `[]` | What to redact: emails, phones, cards, ips, urls, ssn |
| `words` | list of 1 to 10000 strings | no | `[]` | Extra words or phrases to redact |
| `mask` | text, 1 to 50 characters | no | `[REDACTED]` | Replacement text |

Aliases: `text-redactor`.

## totp-generator

Show the current TOTP two-factor code from a Base32 secret or otpauth:// URI, or create a new secret

```bash
kimoyo totp-generator
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `secret` | text, 1 to 2000 characters | no |  | Base32 secret or a full otpauth://totp/ URI |
| `new` | boolean | no | `false` | Create a new random secret and its otpauth:// URI |
| `algorithm` | one of: sha1, sha256, sha512 | no |  | HMAC algorithm (default: from the URI, else sha1) |
| `digits` | integer, 6 to 8 | no |  | Code length (default: from the URI, else 6) |
| `period` | integer, 5 to 300 | no |  | Seconds each code is valid (default: from the URI, else 30) |
| `issuer` | text, 1 to 100 characters | no |  | Issuer shown in authenticator apps, for new secrets |
| `account` | text, 1 to 200 characters | no |  | Account name shown in authenticator apps, for new secrets |
| `time` | integer, 0 to 32503680000 | no |  | Unix time in seconds to compute the code for (default: now) |

Aliases: `2fa-code-generator`, `otp-generator`.
