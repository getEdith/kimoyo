# Security and privacy

15 tools.

- [`certificate-inspector`](#certificate-inspector): Decode X.509 certificates, chains and certificate signing requests (PEM or DER): subject, issuer, validity, names, key, extensions and fingerprints
- [`decrypt-text`](#decrypt-text): Decrypt Base64 produced by encrypt-text or encrypt-file back into text
- [`encrypt-text`](#encrypt-text): Encrypt text with a password (AES-256-GCM, Argon2id) into Base64 that decrypt-text reverses
- [`exif-viewer`](#exif-viewer): Read every EXIF field in a photo and flag privacy-sensitive ones such as GPS location and serial numbers
- [`hash-generator`](#hash-generator): Hash text with MD5, SHA-1, SHA-2, SHA-3, BLAKE3, CRC32 or xxHash, or compute an HMAC with a key
- [`key-pair-generator`](#key-pair-generator): Generate Ed25519, ECDSA P-256 or RSA key pairs as OpenSSH, PEM (PKCS#8 and SPKI) or JWK; private keys are written with owner-only permissions
- [`passphrase-generator`](#passphrase-generator): Generate Diceware passphrases from the EFF large or short word list
- [`password-generator`](#password-generator): Generate strong random passwords from chosen character sets, with their entropy
- [`password-hash`](#password-hash): Hash a password with Argon2id or bcrypt for storing in a database, or check a password against an existing $argon2 or $2b$ hash
- [`password-strength`](#password-strength): Rate a password with zxcvbn: score 0 to 4, estimated guesses, crack times and advice
- [`pin-generator`](#pin-generator): Generate random numeric PINs, optionally avoiding repeated and sequential digits
- [`secret-generator`](#secret-generator): Generate cryptographically random secrets and API keys as hex, Base64 or Base64URL
- [`secret-scanner`](#secret-scanner): Find leaked secrets in text, logs, .env, JSON and HAR files: API keys and tokens (AWS, GitHub, Slack, Stripe, Google, OpenAI, Anthropic, npm), private keys, JWTs, Authorization headers, cookies and passwords, with the file, line, column and JSON path of each; secrets are shown only as a short preview
- [`text-redact`](#text-redact): Mask emails, phone numbers, card numbers, IPs, URLs and custom words in text
- [`totp-generator`](#totp-generator): Show the current TOTP two-factor code from a Base32 secret or otpauth:// URI, or create a new secret

## certificate-inspector

Decode X.509 certificates, chains and certificate signing requests (PEM or DER): subject, issuer, validity, names, key, extensions and fingerprints

Inspect a server certificate:

```bash
kimoyo certificate-inspector server.pem
```

Over MCP (`run_tool`):

```json
{
  "name": "certificate-inspector",
  "arguments": {
    "input": "server.pem"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Certificate, chain or CSR file in PEM or DER form |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `x509-decoder`, `ssl-certificate-decoder`, `csr-decoder`.

## decrypt-text

Decrypt Base64 produced by encrypt-text or encrypt-file back into text

Decrypt a note:

```bash
kimoyo decrypt-text S0lNT1lPAQAAAQADAAAAAQAAAAAAAQAYG2Ss6ZkVN1PllakAcj4KBOWqljUkOt5T1ADc8yL1+x8s/FAtzIr70tPRo+YYwktQqb8= --password correct-horse
```

Over MCP (`run_tool`):

```json
{
  "name": "decrypt-text",
  "arguments": {
    "text": "S0lNT1lPAQAAAQADAAAAAQAAAAAAAQAYG2Ss6ZkVN1PllakAcj4KBOWqljUkOt5T1ADc8yL1+x8s/FAtzIr70tPRo+YYwktQqb8=",
    "password": "correct-horse"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The Base64 encrypted text |
| `password` or `password_file` | text, 1 to 1024 characters | yes |  | Password the data was encrypted with; a trailing newline is ignored |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

## encrypt-text

Encrypt text with a password (AES-256-GCM, Argon2id) into Base64 that decrypt-text reverses

Encrypt a note:

```bash
kimoyo encrypt-text 'meet at noon' --password correct-horse
```

Encrypt a text file:

```bash
kimoyo encrypt-text --password correct-horse --text-file notes.txt
```

Over MCP (`run_tool`):

```json
{
  "name": "encrypt-text",
  "arguments": {
    "text": "meet at noon",
    "password": "correct-horse"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The text to encrypt |
| `password` or `password_file` | text, 8 to 1024 characters | yes |  | Password to encrypt with, 8 to 1024 characters; a trailing newline is ignored |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

## exif-viewer

Read every EXIF field in a photo and flag privacy-sensitive ones such as GPS location and serial numbers

Read EXIF and flag private fields:

```bash
kimoyo exif-viewer photo.jpg
```

Image without EXIF:

```bash
kimoyo exif-viewer photo.png
```

Over MCP (`run_tool`):

```json
{
  "name": "exif-viewer",
  "arguments": {
    "input": "photo.jpg"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Image file |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

## hash-generator

Hash text with MD5, SHA-1, SHA-2, SHA-3, BLAKE3, CRC32 or xxHash, or compute an HMAC with a key

SHA-256 of a string:

```bash
kimoyo hash-generator hello --algorithm sha256
```

Every algorithm at once:

```bash
kimoyo hash-generator hello
```

HMAC-SHA256 with a secret key:

```bash
kimoyo hash-generator 'The quick brown fox jumps over the lazy dog' --algorithm sha256 --key key
```

Over MCP (`run_tool`):

```json
{
  "name": "hash-generator",
  "arguments": {
    "text": "hello",
    "algorithm": "sha256"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The text to hash (as UTF-8 bytes) |
| `algorithm` | one of: md5, sha1, sha224, sha256, sha384, sha512, sha512-256, sha3-256, sha3-384, sha3-512, blake3, crc32, xxh64, xxh3-64, xxh3-128, all | no | `all` | Hash algorithm, or all of them |
| `key` | text, 1 to 1024 characters | no |  | Secret key: computes an HMAC instead of a plain hash |
| `key_encoding` | one of: utf8, hex, base64 | no | `utf8` | How the key is written |
| `encoding` | one of: hex, base64 | no | `hex` | Digest encoding |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

## key-pair-generator

Generate Ed25519, ECDSA P-256 or RSA key pairs as OpenSSH, PEM (PKCS#8 and SPKI) or JWK; private keys are written with owner-only permissions

SSH key pair for a laptop:

```bash
kimoyo key-pair-generator --comment ada@example.com -o out/id_ed25519
```

ECDSA P-256 as PEM, printed:

```bash
kimoyo key-pair-generator --type ecdsa-p256 --format pem --print-private
```

RSA key as JWK:

```bash
kimoyo key-pair-generator --type rsa-2048 --format jwk --print-private
```

Over MCP (`run_tool`):

```json
{
  "name": "key-pair-generator",
  "arguments": {
    "comment": "ada@example.com",
    "output": "out/id_ed25519"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `type` | one of: ed25519, ecdsa-p256, rsa-2048, rsa-3072, rsa-4096 | no | `ed25519` | Key algorithm and size |
| `format` | one of: openssh, pem, jwk | no | `openssh` | Key file format |
| `comment` | text, 1 to 200 characters | no |  | Comment stored in OpenSSH keys, such as an email address |
| `print_private` | boolean | no | `false` | Print both keys instead of writing files (the private key is shown on screen) |
| `output` | output path | no |  | Private key file, or a folder; the public key goes next to it with .pub |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `ssh-key-generator`, `rsa-key-generator`, `ed25519-key-generator`.

## passphrase-generator

Generate Diceware passphrases from the EFF large or short word list

Five-word Diceware passphrase:

```bash
kimoyo passphrase-generator --words 5
```

Short words, capitalized, with digits:

```bash
kimoyo passphrase-generator --words 4 --wordlist short --separator ' ' --capitalize first --digits 2
```

Over MCP (`run_tool`):

```json
{
  "name": "passphrase-generator",
  "arguments": {
    "words": 5
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `words` | integer, 3 to 32 | no | `6` | Words per passphrase |
| `count` | integer, 1 to 100 | no | `1` | How many passphrases to generate |
| `wordlist` | one of: large, short | no | `large` | EFF list: large (7776 words) or short (1296 words) |
| `separator` | text, 0 to 5 characters | no | `-` | Text between words |
| `capitalize` | one of: none, first, all, random | no | `none` | Capitalization |
| `digits` | integer, 0 to 10 | no | `0` | Random digits added as one more group |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `diceware`.

## password-generator

Generate strong random passwords from chosen character sets, with their entropy

Three long passwords:

```bash
kimoyo password-generator --length 24 --count 3
```

Easy to read aloud:

```bash
kimoyo password-generator --length 12 --no-symbols --exclude-ambiguous
```

Only some symbols allowed:

```bash
kimoyo password-generator --length 16 --no-digits --symbols '!#$'
```

Over MCP (`run_tool`):

```json
{
  "name": "password-generator",
  "arguments": {
    "length": 24,
    "count": 3
  }
}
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
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `random-password`, `strong-password-generator`.

## password-hash

Hash a password with Argon2id or bcrypt for storing in a database, or check a password against an existing $argon2 or $2b$ hash

Argon2id with OWASP settings:

```bash
kimoyo password-hash --password 'correct horse battery staple'
```

bcrypt at cost 10:

```bash
kimoyo password-hash --password hunter2 --algorithm bcrypt --cost 10
```

Check a login against a stored bcrypt hash:

```bash
kimoyo password-hash --password hunter2 --verify '$2y$10$t35AQiufcc3xD.V2zY5NleUH/aZYgk35blA/zORB0s1DRoqqAL8YW'
```

Check against an Argon2id hash:

```bash
kimoyo password-hash --password password --verify '$argon2id$v=19$m=65536,t=2,p=1$c29tZXNhbHQ$CTFhFdXPJO1aFaMaO6Mm5c8y7cJHAph8ArZWb2GRPPc'
```

Over MCP (`run_tool`):

```json
{
  "name": "password-hash",
  "arguments": {
    "password": "correct horse battery staple"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `password` | text, 1 to 1024 characters | yes |  | The password to hash or check; it is never echoed |
| `algorithm` | one of: argon2id, bcrypt | no | `argon2id` | Hash to create: argon2id (recommended) or bcrypt |
| `verify` | text, 20 to 1000 characters | no |  | An existing hash to check the password against instead of creating one |
| `cost` | integer, 4 to 16 | no | `12` | bcrypt cost; each step doubles the work |
| `memory_mib` | integer, 1 to 1024 | no | `19` | Argon2 memory in MiB |
| `iterations` | integer, 1 to 16 | no | `2` | Argon2 passes over memory |
| `parallelism` | integer, 1 to 16 | no | `1` | Argon2 lanes |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `bcrypt-generator`, `argon2-hash`, `password-verify`.

## password-strength

Rate a password with zxcvbn: score 0 to 4, estimated guesses, crack times and advice

A common password:

```bash
kimoyo password-strength --password password
```

A long passphrase:

```bash
kimoyo password-strength --password 'correct-horse-battery-staple-91!'
```

Penalize the user's own name:

```bash
kimoyo password-strength --password zorbquaxle1990 --user-inputs zorbquaxle
```

Over MCP (`run_tool`):

```json
{
  "name": "password-strength",
  "arguments": {
    "password": "password"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `password` | text, 1 to 256 characters | yes |  | The password to rate; it is never stored or echoed |
| `user_inputs` | list of 0 to 100 strings | no | `[]` | Words tied to the user, such as their name or email, that make a password weaker |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `password-checker`.

## pin-generator

Generate random numeric PINs, optionally avoiding repeated and sequential digits

Five 6-digit PINs without easy patterns:

```bash
kimoyo pin-generator --length 6 --count 5 --avoid-weak
```

Over MCP (`run_tool`):

```json
{
  "name": "pin-generator",
  "arguments": {
    "length": 6,
    "count": 5,
    "avoid_weak": true
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `length` | integer, 3 to 32 | no | `6` | Digits per PIN |
| `count` | integer, 1 to 1000 | no | `1` | How many PINs to generate |
| `avoid_weak` | boolean | no | `false` | Reject PINs made of one repeated digit or a straight sequence such as 1234 |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

## secret-generator

Generate cryptographically random secrets and API keys as hex, Base64 or Base64URL

256-bit hex secret:

```bash
kimoyo secret-generator --bytes 32
```

Two URL-safe API keys:

```bash
kimoyo secret-generator --bytes 24 --encoding base64url --count 2
```

Over MCP (`run_tool`):

```json
{
  "name": "secret-generator",
  "arguments": {
    "bytes": 32
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `bytes` | integer, 1 to 1024 | no | `32` | Random bytes per secret |
| `encoding` | one of: hex, base64, base64url | no | `hex` | Output encoding |
| `count` | integer, 1 to 100 | no | `1` | How many secrets to generate |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `random-hex`, `random-base64`, `api-key-generator`.

## secret-scanner

Find leaked secrets in text, logs, .env, JSON and HAR files: API keys and tokens (AWS, GitHub, Slack, Stripe, Google, OpenAI, Anthropic, npm), private keys, JWTs, Authorization headers, cookies and passwords, with the file, line, column and JSON path of each; secrets are shown only as a short preview

Scan pasted config:

```bash
kimoyo secret-scanner --text $'DEBUG=true\nGITHUB_TOKEN=ghp_0123456789abcdefghijABCDEFGHIJ012345\n'
```

Scan a HAR capture:

```bash
kimoyo secret-scanner session.har
```

Over MCP (`run_tool`):

```json
{
  "name": "secret-scanner",
  "arguments": {
    "text": "DEBUG=true\nGITHUB_TOKEN=ghp_0123456789abcdefghijABCDEFGHIJ012345\n"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | no |  | Files to scan, such as .har, .json, .env, .log or source files |
| `text` or `text_file` | text, 1 to 67108864 characters | no |  | Text to scan instead of files |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `secrets-scan`, `har-secrets`, `leak-detector`.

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
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `text-redactor`.

## totp-generator

Show the current TOTP two-factor code from a Base32 secret or otpauth:// URI, or create a new secret

Code for a Base32 secret at a fixed time:

```bash
kimoyo totp-generator --secret GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ --digits 8 --time 59
```

Code from an otpauth:// URI:

```bash
kimoyo totp-generator --secret 'otpauth://totp/ACME%20Co:alice@example.com?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&issuer=ACME%20Co&digits=8' --time 1111111109
```

Create a new secret:

```bash
kimoyo totp-generator --new --issuer Kimoyo --account ada@example.com
```

Over MCP (`run_tool`):

```json
{
  "name": "totp-generator",
  "arguments": {
    "secret": "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ",
    "time": 59,
    "digits": 8
  }
}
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
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `2fa-code-generator`, `otp-generator`.
