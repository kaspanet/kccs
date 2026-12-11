```
KCC: ?
Title: Deployed Purpose 45 Multisig Layout
Description: Documents the purpose 45 multisig layout of deployed Kaspa wallets, so that funds held in them can be found and spent.
Authors: InKasWeRust (@InKasWeRust) <kassigner@proton.me>
Status: Draft
Type: Informational
Created: 2026-12-11
```

## Table of Contents

1. [Abstract](#1-abstract)
2. [Motivation](#2-motivation)
3. [Specification](#3-specification)
4. [Rationale](#4-rationale)
5. [Conformance Vectors](#5-conformance-vectors)
6. [Reference Implementation](#6-reference-implementation)
7. [Security Considerations](#7-security-considerations)
8. [References](#8-references)
9. [Copyright](#9-copyright)

## 1. Abstract

This document describes the multisig wallet layout shared by the two wallets
maintained in `kaspanet` that create multisig accounts: the Go wallet
distributed with kaspad and the wallet of rusty-kaspa. The layout consists of
an account key at `m/45'/111111'/0'`, an order of cosigners taken from their
serialized account keys, one derivation branch per cosigner, and an address
that commits to an `M`-of-`N` redeem script. The document introduces no new
convention. It records the existing one precisely enough for an independent
implementation to derive the same addresses and construct the same spends, and
it provides vectors produced by rusty-kaspa and checked against the Go wallet.

## 2. Motivation

A multisig address commits to the cosigners' keys, their order, their
derivation paths, and the form of the script. An implementation that differs
in any of these derives addresses that are valid but that no cosigner
monitors, and it reports no funds where funds exist.

The layout is currently defined only by the source code of the two wallets.
Implementers of hardware signers, watch-only wallets, and recovery tools need
a single description that they can implement and test against.

## 3. Specification

The key words "MUST", "MUST NOT", "REQUIRED", "SHALL", "SHALL NOT", "SHOULD",
"SHOULD NOT", "RECOMMENDED", "NOT RECOMMENDED", "MAY", and "OPTIONAL" in this
document are to be interpreted as described in
[RFC 2119](https://www.rfc-editor.org/rfc/rfc2119) and
[RFC 8174](https://www.rfc-editor.org/rfc/rfc8174).

This document is Informational. Its requirements apply to an implementation
that claims compatibility with the deployed layout.

### 3.1 Scope and Sources

The layout is described as implemented by the following revisions:

| Wallet | Repository | Revision |
| --- | --- | --- |
| rusty-kaspa | `kaspanet/rusty-kaspa` | v2.1.0, commit `01b532e8b553523216471682649693af92f0fd16` |
| Go wallet | `kaspanet/kaspad`, directory `cmd/kaspawallet` | commit `88bd604397e6b695a6c6f392f3f24ba66a32cfeb` |

The full node in `kaspanet/kaspad` is deprecated in favor of rusty-kaspa;
the repository states that the wallet in `cmd/kaspawallet` remains maintained.

Each subsection names the source files that implement it. Paths of the Go
wallet are relative to `cmd/kaspawallet`.

The following are outside the scope of this document: wallet storage, the
exchange of account keys between cosigners, and the format in which a
partially signed transaction is passed between them. The two wallets differ
in all three.

### 3.2 Terms

- **Account key**: a cosigner's extended public key at the account path of
  Section 3.3.
- **Group**: the `N` account keys of a multisig wallet, its threshold `M`,
  and the value of its `ecdsa` flag (Section 3.10).
- **Cosigner index**: the zero-based position of an account key in the order
  of Section 3.4.
- **Child key**: the public key derived from an account key at a given
  cosigner index, chain, and address index.

### 3.3 Account Key

Each cosigner derives an account key from its seed using BIP32
[[1]](#ref-1) at the path:

```text
m / 45' / 111111' / 0'
```

All three levels are hardened. The coin type is 111111 on every network,
including testnet. Both wallets use account 0.

The key is serialized as defined by BIP32: a 4-byte version followed by 74
bytes containing the depth, the parent fingerprint, the child number, the
chain code, and the compressed public key.

The version, and therefore the prefix of the Base58 text, depends on the
wallet and the network. The 74 bytes that follow it do not.

| Text prefix | Written by |
| --- | --- |
| `kpub` | Go wallet on mainnet |
| `ktub`, `kdub`, `ksub` | Go wallet on testnet, devnet, and simnet |
| `xpub` | rusty-kaspa for its own keys, on every network |

Both wallets accept an account key with any of these prefixes.

Sources: rusty-kaspa `wallet/keys/src/derivation/gen1/hd.rs` and
`wallet/core/src/wallet/mod.rs`; Go wallet `libkaspawallet/bip39.go` and
`libkaspawallet/bip32/`.

### 3.4 Cosigner Order

The account keys of a group are placed in a single order, which every later
step uses. The order is the ascending bytewise order of the 74 bytes that
follow the version in each key's serialization.

Both wallets obtain this order by sorting the Base58 text of the keys. Text
order and byte order coincide when all keys carry the same prefix, because
all such texts have equal length and the Base58 alphabet is in ascending
ASCII order. They do not coincide across prefixes. An implementation MUST
either compare the 74 bytes directly or convert all keys to a common prefix
before comparing text.

Because keys derived at the path of Section 3.3 share the same depth, the
parent fingerprint is the first field in which they can differ, and in
practice the one that decides; where two fingerprints coincide, the fields
that follow decide. The order is therefore not an order of public keys, and it
differs from the orders of BIP45 [[3]](#ref-3) and BIP67 [[4]](#ref-4).

The order depends only on the account keys and is therefore the same for
every address of the group. The child keys of an address are not sorted
again (Section 3.6).

Sources: rusty-kaspa `wallet/core/src/wallet/mod.rs`
(`import_multisig_with_mnemonic`); Go wallet `libkaspawallet/keypair.go`.

### 3.5 Cosigner Index

A wallet's cosigner index is the position of its own account key in the
order. A wallet that holds several keys of the group uses the lowest of their
positions. A watch-only wallet, which holds none, uses 0.

Sources: rusty-kaspa `wallet/core/src/wallet/mod.rs` and
`wallet/core/src/derivation.rs`; Go wallet `libkaspawallet/keypair.go` and
`create.go`.

### 3.6 Address Derivation

An address is identified by a cosigner index, a chain, and an address index,
all unhardened, below the account:

```text
m / 45' / 111111' / 0' / cosigner_index / chain / address_index
```

`chain` is 0 for receive addresses and 1 for change addresses.

For a given address, every account key of the group is derived at the same
three values, which yields `N` child keys. The child keys retain the cosigner
order of their account keys and are not sorted again.

A wallet issues addresses under its own cosigner index. The funds of a group
are consequently distributed over as many as `N` branches.

Sources: rusty-kaspa `wallet/keys/src/derivation/gen1/hd.rs` and
`wallet/core/src/derivation.rs`; Go wallet `daemon/server/address.go` and
`libkaspawallet/transaction.go`.

### 3.7 Redeem Script

For a group of two or more keys, the redeem script is:

```text
<M> <key 1> <key 2> ... <key N> <N> OP_CHECKMULTISIG
```

Each key is the 32-byte x-only form of a child key, pushed with `OP_DATA_32`
(`0x20`). `OP_CHECKMULTISIG` is `0xae`.

`M` and `N` are encoded as the script builder encodes an integer: values 1 to
16 as the single opcodes `OP_1` to `OP_16` (`0x51` to `0x60`), and values 17
to 20 as a one-byte push, `0x01` followed by the value.

Sources: rusty-kaspa `crypto/txscript/src/standard/multisig.rs` and
`crypto/txscript/src/script_builder.rs`; Go wallet
`libkaspawallet/transaction.go`.

### 3.8 Address

The address pays to the hash of the redeem script. Its script public key is:

```text
OP_BLAKE2B <hash> OP_EQUAL
```

encoded as `0xaa 0x20 <hash> 0x87`, where `hash` is unkeyed BLAKE2b with a
32-byte output computed over the redeem script. The address encodes `hash`
with the script-hash version, 8.

Source: rusty-kaspa `crypto/txscript/src/standard.rs`.

### 3.9 Groups of One Key

Neither wallet derives a pay-to-script-hash address from a single key.

rusty-kaspa accepts a multisig account with one key and derives
pay-to-public-key addresses for it at the paths of Section 3.6. The Go wallet
treats a single key as a single-signer wallet, which uses purpose 44 and a
path without a cosigner level.

An implementation that intends the funds of a one-key group to be found by
rusty-kaspa MUST derive pay-to-public-key addresses for it, and MUST NOT
derive the address of a 1-of-1 redeem script.

Source: rusty-kaspa `wallet/core/src/derivation.rs` (`create_address`).

### 3.10 The `ecdsa` Flag

Both wallets define a flag named `ecdsa`. It affects the script only; the
paths, the cosigner order, and the pay-to-script-hash form are unchanged.

| | `ecdsa` unset | `ecdsa` set |
| --- | --- | --- |
| Keys in the redeem script | 32 bytes, x-only, `OP_DATA_32` | 33 bytes, compressed, `OP_DATA_33` (`0x21`) |
| Final opcode | `OP_CHECKMULTISIG` (`0xae`) | `OP_CHECKMULTISIGECDSA` (`0xa9`) |
| Address of a one-key group | Schnorr public key, version 0 | ECDSA public key, version 1 |

At the revisions of Section 3.1, support for the flag is as follows.

The Go wallet creates wallets, signs, and spends with the flag set (`--ecdsa`).

rusty-kaspa derives the corresponding address when `create_address` or
`create_multisig_address` is called with `ecdsa` set. Its wallet creates
multisig accounts with `ecdsa` false, and its functions that import Go wallet
files refuse a file in which the flag is set, with the error `ecdsa currently
not suppoerted`. Its transaction signers produce Schnorr signatures.

The remainder of this document describes the layout with `ecdsa` unset. The
conformance vectors additionally give, for each address, the address derived
from the same keys with the flag set.

Sources: rusty-kaspa `wallet/core/src/derivation.rs` and
`wallet/core/src/wallet/mod.rs`; Go wallet `config.go`,
`libkaspawallet/transaction.go`, and `libkaspawallet/sign.go`.

### 3.11 Spending

The signature script of an input that spends an address of Section 3.8 is:

```text
<signature 1> ... <signature M> <redeem script>
```

Each signature is a single 65-byte push (`0x41`) containing the 64-byte
signature followed by the signature hash type. The redeem script is pushed
last, as data. Unlike Bitcoin's `OP_CHECKMULTISIG`, the script consumes no
additional leading element.

The signature script carries exactly `M` signatures: the engine takes `M`
of them from the stack, and a spend that leaves more than one element on
the stack fails.

Signatures MUST appear in the order of their keys in the redeem script. The
script engine iterates over the keys once; a key that does not verify the
current signature is consumed and is not tried again, so any other order
fails.

The signature operation count of the input is `N`.

Sources: rusty-kaspa `crypto/txscript/src/lib.rs` and
`wallet/core/src/account/variants/multisig.rs`; Go wallet
`libkaspawallet/transaction.go` and `libkaspawallet/sign.go`.

### 3.12 Limits

`N` is at least 1 and at most 20. `M` is at most `N` and MUST be at least 1
(Section 7).

Sources: rusty-kaspa `crypto/txscript/src/lib.rs`
(`MAX_PUB_KEYS_PER_MUTLTISIG`) and `crypto/txscript/src/standard/multisig.rs`.

### 3.13 Scanning

The two wallets search for funds differently. The Go wallet scans every
cosigner branch on both chains. A rusty-kaspa multisig account derives and
scans only the branch of its own cosigner index.

Funds received through another cosigner's wallet are located on that
cosigner's branch. An implementation that recovers a group SHOULD scan every
cosigner index from 0 to `N - 1` on both chains.

Both wallets search a limited range of indexes on each branch and skip
addresses that hold nothing now, so a search that finds nothing proves
nothing beyond the range searched.

Sources: rusty-kaspa `wallet/core/src/derivation.rs` and
`wallet/core/src/account/mod.rs`; Go wallet `daemon/server/sync.go`.

## 4. Rationale

The layout is documented rather than redesigned because funds are held under
it. Any later derivation scheme leaves those funds where they are, and
wallets that support the later scheme still need the existing layout in order
to find them.

The cosigner order is defined over bytes although both wallets sort text. The
two definitions agree for each wallet's own keys, but only the byte
definition is independent of the text prefix, which differs between the
wallets.

Section 3.13 recommends scanning every cosigner branch because scanning is
a difference between the two wallets that hides funds: a rusty-kaspa
account does not find funds on the other cosigners' branches, which the Go
wallet reports.

This document records the existing layout and proposes no change to any
other derivation scheme. A scheme that also uses purpose 45 may need to take
two properties of the deployed layout into account: it uses coin type 111111
on testnet as well as on mainnet, and every level below its account key
`m/45'/111111'/0'` is unhardened.

## 5. Conformance Vectors

The vectors below are an extract of
[`kcc-XXXX/vectors/conformance.json`](kcc-XXXX/vectors/conformance.json),
which is authoritative. All byte strings are lowercase hexadecimal without a
`0x` prefix.

The vectors were produced by the program in
[`kcc-XXXX/generator`](kcc-XXXX/generator). It imports
each group into the rusty-kaspa wallet through
`import_multisig_with_mnemonic`, once for each member, and records the stored
key order, the member's cosigner index, and the derived addresses. For each
address it also records the child keys, the redeem script, and the script
public key, computed with rusty-kaspa's key managers and script builders, and
it aborts if these do not yield the address reported by the wallet.

The program in [`kcc-XXXX/go-check`](kcc-XXXX/go-check) derives the same
values with the Go wallet's library, `libkaspawallet`. The 5 account keys are
identical, and so are the 68 addresses of the groups of two or more keys, each
with `ecdsa` unset and set, 136 comparisons in all. Addresses of the one-key
group are not compared (Section 3.9).

The file covers the following cases.

| Case | Location in the file |
| --- | --- |
| Account keys as `xpub` and `kpub`, with their 74 bytes | `account_keys` |
| Agreement of text order and byte order | `cosigner_order_of_all_keys` |
| Groups 1-of-1, 1-of-2, 2-of-2, 2-of-3, 3-of-5, and 5-of-5 | `groups` |
| Cosigner index of each member | `groups[].wallets[].cosigner_index` |
| Receive and change addresses with child keys and scripts | `groups[].wallets[].addresses` |
| Addresses with `ecdsa` set | `groups[].wallets[].addresses[].ecdsa` |
| Testnet | `testnet` |
| `M` and `N` greater than 16 | `numbers_above_16` |

### 5.1 Account Keys

The mnemonics are the published BIP39 [[2]](#ref-2) test mnemonics, with an
empty passphrase. These mnemonics are public: funds sent to any address
derived from them can be taken by anyone.

| Index | Mnemonic | Account key |
| --- | --- | --- |
| 0 | `abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about` | `kpub2JKepGqGb3usUsEfD7JgwbFZav8Nu2z4dBZQ42hg8JUGnCbLUb9phbpZW2TQuk2DmayefGMiVzCK7EL9hPbr2K2vVzSk8SpuUwwqTLq8y14` |
| 1 | `legal winner thank year wave sausage worth useful legal winner thank yellow` | `kpub2KWW4FkPpbY693iKs1QkHfEx4FnWb1Zjxnj2jJnHgeLdxZ9qTVcw6oFqesB4ESG6kkXuYnBTFbZEB6fxVH8n12pLg2VgwrRnXm27PDKhSJb` |
| 2 | `letter advice cage absurd amount doctor acoustic avoid letter advice cage above` | `kpub2HsSgXYHwaKBsnGum6TqSMwDxSftigsAo47YMMKBNiGs48fNFdaiVN8H2yrj4yPbNxWtXDfTc7biouRN8bnMtMzydz6ddGko1eK9y5QewD9` |

The 74 bytes of these keys begin `03 594150e1`, `03 fac137e2`, and
`03 1bc6a88d` respectively: depth 3 followed by the parent fingerprint. The
cosigner order of the three keys is therefore 2, 0, 1.

### 5.2 A 2-of-3 Group

The group consists of keys 0, 1, and 2 with `M` equal to 2.

| Member | Cosigner index | First receive address |
| --- | --- | --- |
| 2 | 0 | `kaspa:pruvxj2m4sxchttdqt8ayu30ud4ehvsjwk82ck6wrecd34p80w605ckwtgdsy` |
| 0 | 1 | `kaspa:pzhy4cq7lm0fdzflz7jfl2szk3z68rzu3a6jjhm2l4nw8x73er93ua5uxelxn` |
| 1 | 2 | `kaspa:ppc6q9l3n0mkekvc8mgl3g93hcqmxyt5ghatdju5uc3lgmgf58g0w6ajjv70k` |

The address of member 0 at `m/45'/111111'/0'/1/0/0` is derived as follows.

```text
Child keys in cosigner order, compressed:
  02572cc74e6b5efda8313035dd7a19ba2b90a7da60ff53f75489582d3b81b3ad42
  0393743a1020cc6afe2a9aaed750db7b4862c28c6c08986c6825269950dc99cdd3
  0396c0d19918d876b0dee3cd01924fdd89819acddc657bef25250115f8a37d0332

Redeem script:
  52
  20 572cc74e6b5efda8313035dd7a19ba2b90a7da60ff53f75489582d3b81b3ad42
  20 93743a1020cc6afe2a9aaed750db7b4862c28c6c08986c6825269950dc99cdd3
  20 96c0d19918d876b0dee3cd01924fdd89819acddc657bef25250115f8a37d0332
  53
  ae

Script public key:
  aa20ae4ae01efede96893f17a49faa02b445a38c5c8f75295f6afd66e39bd1c8cb1e87

Address:
  kaspa:pzhy4cq7lm0fdzflz7jfl2szk3z68rzu3a6jjhm2l4nw8x73er93ua5uxelxn

Address with ecdsa set:
  kaspa:pqgnjvprk0t6jh40htk8tzgdxl75gu2cq8543lehyafn7g9c2g6jz4yw88cc6
```

On testnet the same member's first receive address is
`kaspatest:pzhy4cq7lm0fdzflz7jfl2szk3z68rzu3a6jjhm2l4nw8x73er93uuj6akphh`.
The redeem script and its hash are identical; only the address prefix and
its checksum differ.

### 5.3 A One-Key Group

The group consists of key 0 alone. At `m/45'/111111'/0'/0/0/0` its child key
is `035af530bf6ea94042c90a101e7e48dbdf9513fb6924e6766aadb80005caa0e250` and
its address is
`kaspa:qpd02v9ld655qskfpggpuljgm00e2ylmdyjwvan24kuqqpw25r39q4xyg3rd5`, a
pay-to-public-key address for that key.

### 5.4 Thresholds and Key Counts Above 16

A 17-of-20 redeem script begins with `01 11` and ends with `01 14 ae`. The
complete script is given in the file under `numbers_above_16`. Its twenty
keys are derived from a single account key and do not form a wallet group;
the case illustrates the integer encoding only.

## 6. Reference Implementation

The implementations of the layout are the two wallets listed in Section 3.1.
The generator and the cross-check in this document's directory invoke those
wallets and do not implement the layout themselves.

## 7. Security Considerations

**Dependence of the order on key metadata.** The cosigner order is computed
from the serialized account key, in which the depth, the parent fingerprint,
and the child number precede the public key. The same public key serialized
with different metadata can take a different place in the order, and every
address of the group then changes. An implementation SHOULD preserve account
keys exactly as supplied by the cosigners.

**Unordered keys.** A wallet that derives addresses from the keys in the
order in which they were entered, rather than in the order of Section 3.4,
derives valid addresses that the other cosigners do not share. The same
result follows from sorting key texts with different prefixes. Watch-only
configurations are the most exposed, because the wallet holds no key of its
own from which the error could be detected.

**Zero threshold.** A redeem script with `M` equal to 0 is satisfied without
any signature, so any party that knows the redeem script can spend from it.
An implementation MUST NOT create a group with a zero threshold and SHOULD
refuse to sign for one.

**Repeated keys.** The script engine does not compare the keys of a redeem
script. Two account keys that carry the same public key, whatever their
prefix, metadata or chain code, are controlled by one private key, whose
holder can supply two of the `M` signatures. An implementation SHOULD NOT
create such a group, and SHOULD check that the keys of each redeem script
are distinct in their x-only form: two keys with the same x-only form are
controlled by one private key in either script form. An implementation that
recovers an existing group derives its addresses as they are and SHOULD warn
that fewer than `M` independent signers may be able to spend from it.

**Unhardened levels.** The three levels below the account key are not
hardened, so that each cosigner can derive the others' child keys. As in
BIP32, anyone who holds an account key and one private child key derived
from it can compute the account's private key. Since every cosigner holds
every account key of the group, a leaked child private key exposes that
cosigner's whole account.

**Privacy.** A party that holds all `N` account keys can derive every address
of the group. The redeem script, and with it every child key of the address,
is published when the address is first spent from.

**Agreement on `ecdsa`.** The two script forms of Section 3.10 yield
different addresses from the same keys. Cosigners that do not use the same
value of the flag do not share addresses.

## 8. References

- <a id="ref-1"></a>[1] [BIP32, Hierarchical Deterministic Wallets](https://github.com/bitcoin/bips/blob/8455d73ddfd763c1057e176d4919b0b061c786f6/bip-0032.mediawiki).
- <a id="ref-2"></a>[2] [BIP39, Mnemonic code for generating deterministic keys](https://github.com/bitcoin/bips/blob/8455d73ddfd763c1057e176d4919b0b061c786f6/bip-0039.mediawiki).
- <a id="ref-3"></a>[3] [BIP45, Structure for Deterministic P2SH Multisignature Wallets](https://github.com/bitcoin/bips/blob/8455d73ddfd763c1057e176d4919b0b061c786f6/bip-0045.mediawiki).
- <a id="ref-4"></a>[4] [BIP67, Deterministic Pay-to-script-hash multi-signature addresses through public key sorting](https://github.com/bitcoin/bips/blob/8455d73ddfd763c1057e176d4919b0b061c786f6/bip-0067.mediawiki).

## 9. Copyright

Copyright and related rights waived via [CC0](LICENSE.md).
