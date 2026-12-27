```
KCC: ?
Title: Kaspa Account Abstraction (KAA)
Description: KAA lets a wallet receive payments at a permanent address and change how it authorizes spending.
Authors: Ori Newman (@someone235)
Status: Draft
Type: Standards Track
Category: Application
Requires: KCC-1, KIP-17, KIP-20
```

## Table of Contents

- [Abstract](#abstract)
- [Motivation](#motivation)
- [Specification](#specification)
  - [1. Programs and state](#1-programs-and-state)
  - [2. Registry genesis](#2-registry-genesis)
  - [3. Receiving payments](#3-receiving-payments)
  - [4. Opening an account](#4-opening-an-account)
  - [5. Spending and changing policy](#5-spending-and-changing-policy)
    - [Rotating hashed Schnorr or ECDSA keys](#rotating-hashed-schnorr-or-ecdsa-keys)
  - [6. Discovery and recovery](#6-discovery-and-recovery)
- [Rationale](#rationale)
- [Backwards Compatibility](#backwards-compatibility)
- [Conformance Vectors](#conformance-vectors)
- [Security Considerations](#security-considerations)
- [Copyright](#copyright)

## Abstract

Kaspa Account Abstraction (KAA) separates a permanent receiving address from
the policy that authorizes spending. A wallet can derive the address offline,
receive payments and use one of them to open the account. Each free-range
UTXO in a shared covenant represents an interval of available identifiers.
Opening consumes the range containing the identifier, so the same account can
open only once. A single transaction can then rotate the signing key or
replace the controller for every payment to that address, including payments
the transaction leaves unspent.

## Motivation

Suppose Alice wants to use a one-time signature scheme. An exchange has her
withdrawal address on file. If the address commits directly to a one-time
key, what happens when the exchange pays her again after she has used it?

With KAA, Alice gives the exchange a regular pay-to-script-hash (P2SH)
address. The exchange pays her 100 KAS and a friend pays her another 20 KAS
while she is offline. Alice uses the first payment to open her account
without using her signing key. She spends the second payment with her first
key and installs the next key in the same transaction. The exchange can keep
using the address indefinitely.

This requires two properties. Alice must be able to derive the address before
she knows which outpoint will fund the account. And once she has changed
keys, nobody may use another payment to reinstall the initial key.

## Specification

The key words "MUST", "MUST NOT", "REQUIRED", "SHALL", "SHALL NOT", "SHOULD",
"SHOULD NOT", "RECOMMENDED", "NOT RECOMMENDED", "MAY", and "OPTIONAL" in this
document are to be interpreted as described in RFC 2119 and RFC 8174.

### 1. Programs and state

KAA uses the Program ABI and P2SH envelope of [KCC-1](kcc-0001.md),
transaction introspection from
[KIP-17](https://github.com/kaspanet/kips/blob/e4ae2332117b5cb68bd6188e065ef885b6d17939/kip-0017.md)
and the Covenant IDs and output bindings of
[KIP-20](https://github.com/kaspanet/kips/blob/e4ae2332117b5cb68bd6188e065ef885b6d17939/kip-0020.md).
Indices are zero-based. Amounts are in sompi.

| UTXO | Redeem script | Covenant ID | Purpose |
| --- | --- | --- | --- |
| Coin | `Receive(C,s)` | Unbound | Holds a payment to the permanent address. |
| Free range | `Free(a,b)` | `C` | Reserves the inclusive interval from `a` through `b` for future claims. |
| Account | `Account(s,D)` | `C` | Assigns slot `s` to the current controller `D`. |
| Controller | Policy-specific program | `D` | Authorizes transactions and updates its own state. |

This convention fixes how programs interact. Each deployment supplies its
own executable templates. Wallets using the same deployment and initial
controller script derive the same address. A wallet MUST pin the templates
and parameters for as long as it uses addresses from that deployment.

A deployment MUST publish the network, registry genesis transaction and
authorizing input, the exact KCC-1 template prefix and suffix for each of
`Free`, `Account` and `Receive`, and four parameters. The range reserve `r`,
minimum account balance `m` and initial controller balance `d` MUST be
positive. The maximum opening fee contribution `f_max` MUST be nonnegative.
The applicable scripts MUST enforce these parameters. In particular, the
receive program commits to the fee cap before the first payment.

Each template has two `byte[32]` state fields in the order shown in the
table. The three sets of possible programs MUST be disjoint. Given fields
`x` and `y`, the exact redeem script is

```text
prefix || 20 || x || 20 || y || suffix
```

Here `20` is the hexadecimal push opcode. Write `H(R)` for the unkeyed
32-byte BLAKE2b commitment to the complete redeem script `R` and `P2SH(R)`
for version 0 with script `aa 20 || H(R) || 87`. Every script comparison
MUST include the version. Programs MUST authenticate the templates used to
reconstruct other programs and continuations as in KCC-1 Section 3.7.
A witness alone cannot select a template.

Programs MUST expose the following entrypoints using KCC-1 argument encoding
and dispatch. The controller defines the contents of `proof` and its own
state encoding. KAA does not prescribe a signature scheme.

| Program | Function signature | Arguments in order |
| --- | --- | --- |
| Free | `claim(byte[])` | Initial controller redeem script `R0` |
| Receive | `fund(byte[32],byte[32])` | Range endpoints `a, b` |
| Receive | `spend(int,byte[32])` | Account input index `i`, current controller ID `D` |
| Account | `advance(int,byte[32])` | Controller input index `j`, next controller ID `D_next` |
| Controller | `authorize(int,bool,byte[])` | Account input index `i`, replacement flag, `proof` |

Every supplied index MUST select an existing input or output of the specified
kind. All checks refer to the actual transaction and spent UTXOs. Each
continuation check MUST verify the complete script public key, Covenant ID
and authorizing input. Continuation counts are local to the authorizing
input, using the KIP-20 authorized-output context. Even when several accounts
under `C` participate, each validates its own transition independently.
There is no shared transition under KCC-1 Section 3.8.1.

### 2. Registry genesis

Let `M = 2^256 - 1`. Slots and interval endpoints are unsigned integers
encoded as 32 bytes, most significant byte first. Comparisons MUST use all
32 bytes. A valid range has `0 <= a <= b <= M`. For example, a script can
compare the bytes lexicographically, treating each byte as unsigned.

Before using a registry, a wallet MUST verify that the complete KIP-20
genesis group for its nonzero ID `C` consists of `Free` outputs of value
`r` whose intervals partition `[0,M]` exactly. It MUST verify the scripts
and recompute `C` from the authorizing outpoint and the ordered group.
A single `Free(0,M)` suffices. A deployment MAY start with several
disjoint ranges to allow concurrent claims from the outset.

Free ranges and accounts MUST obtain `C` from their own spent UTXO.
This allows the genesis scripts to be constructed before `C` is known.

### 3. Receiving payments

For each new account the wallet constructs the initial controller redeem
script `R0`. The script MUST fix the initial authority independently of the
funding outpoint, the identity of the initializer and any other data the
initializer can choose. The wallet computes

```text
s                 = H(R0)
account identity  = (C, s)
receiving address = the network's P2SH address for H(Receive(C,s))
```

The digest bytes are used directly, without reversal. A wallet deriving
multiple accounts from a seed MUST use distinct initial controller states
for distinct accounts. The controller policy determines key derivation.

A sender pays the address by creating an unbound output with script public
key `P2SH(Receive(C,s))`. Receiving requires no registry lookup or account
input. The coin MUST allow only the two paths below, whether it arrived
before or after opening.

### 4. Opening an account

The wallet finds the live `Free(a,b)` containing `s`. Opening consumes that
range and a funding UTXO. The following layout applies even when someone
other than the owner funds the claim.

| Position | Contents | Binding |
| --- | --- | --- |
| Input 0 | `Free(a,b)` of value `r` | `C` |
| Input 1 | Funding UTXO of value `V`, typically a coin at the receiving address | Unbound |
| Inputs 2 onward | Optional, independently authorized funding | As required by their own scripts |
| Output 0 | `P2SH(R0)` of value `d` | Genesis of `D` from input 1 |
| Output 1 | `Account(s,D)` of value `v >= m` | Continuation of `C` from input 0 |
| Outputs 2 onward | Nonempty residual ranges, in ascending order, each of value `r` | Continuations of `C` from input 0 |

#### Range checks

`claim` MUST enforce the input positions and the complete output layout
above. It MUST compute `s = H(R0)`, require `a <= s <= b` and produce exactly
the following residual ranges, in order.

1. If `a < s`, produce `Free(a,s-1)`.
2. If `s < b`, produce `Free(s+1,b)`.

Implementations MUST test the inequalities before subtracting or adding.
A singleton leaves no ranges. If there are `k` residual ranges, input 0
MUST authorize exactly `1 + k` continuations and the transaction MUST have
exactly `2 + k` outputs.

For example, claiming slot 30 in `[20,50]` leaves `[20,29]` and `[31,50]`.
The account occupies the missing slot and names the controller created in
the same transaction.

```mermaid
flowchart TD
    F["Free(20,50)"] --> T["Claim 30"]
    P["Funding coin"] --> T
    T --> D["Controller D"]
    T --> A["Account(30,D)"]
    T --> L["Free(20,29)"]
    T --> R["Free(31,50)"]
```

The range MUST inspect output 0's binding directly, require authorizing
input 1 and require a nonzero `D` distinct from `C`. KIP-20 excludes genesis
outputs from `OpAuthOutputCount`. The builder can compute

```text
D = covenant_id(input[1].previous_outpoint, [(0, output[0])])
```

before constructing output 1. The KIP-20 hash excludes the binding itself.
Changing the funding outpoint changes `D` while leaving the address intact.

#### Funding from a payment

`fund` MUST run only at input 1. It MUST authenticate input 0 as
`P2SH(Free(a,b))` under the coin's `C` and output 1 as
`P2SH(Account(s,D))` under the same `C`, authorized by input 0, using the
coin's own `s` and output 0's `D`. The authenticated range script enforces
the rest of the layout. In particular, it binds the claimed slot to `R0`.

The coin MUST enforce the following inequality using actual output values
and checked arithmetic.

```text
v + d + k*r >= V + r - f_max
```

With additional inputs worth `E`, the total transaction fee can therefore
reach `f_max + E`. An interior split also locks one additional range reserve.
That reserve is separate from the fee. Only one coin can invoke `fund`,
so two deposits cannot both count the same account output as repayment.
A wallet without a large enough deposit can use external funding.

Opening requires no signature from the initial controller. Anyone who knows
`R0` can submit a claim. Even if another party wins the race using its own
funding, the controller script must match the commitment in Alice's address.
Her unspent payments then follow the ordinary spending path.

### 5. Spending and changing policy

The account and controller are spent together. Each coin spent alongside
them checks the same account. A transaction MAY spend just the account
and controller, for example to change policy. When one input checks another
input's invocation, it MUST verify the canonical KCC-1 invocation, including
the dispatch tag, against that input's actual signature script.

1. **Coin.** `spend(i,D)` MUST require input `i` to carry `C` and have
   exactly `P2SH(Account(s,D))` for the coin's own `s`. Multiple coins can
   refer to the same account input.
2. **Account.** `advance(j,D_next)` at input `i` MUST require input `j` to
   carry the current `D`. It MUST verify that the `authorize` invocation
   names `i` and sets its replacement flag to `D_next != D`. It MUST require
   exactly one continuation authorized by `i`, with `Account(s,D_next)`
   under `C` and value at least `m`. The next ID MUST be nonzero and
   distinct from `C`. The account MUST NOT permit closure or release its slot.
3. **Controller.** `authorize` MUST check that the named account's `advance`
   invocation selects this controller input and that the replacement flag
   agrees with the account transition. Its policy MUST authorize the transaction,
   including the spent outpoints, amounts, destinations, covenant bindings
   and successor states. Other entrypoints MUST NOT approve an account spend.

A controller MUST start with a single genesis output. While it controls an
account, every spend MUST preserve exactly one continuation under `D` with
the policy's permitted next program and state, unless the account replaces
it. This keeps any other UTXO under `D` from acting as an alternate signer.

For a replacement, the current policy MUST explicitly authorize the new ID.
Before approving, the wallet MUST verify that the new lineage has a single
genesis output and will have exactly one live controller with the intended
program and authority after the transaction. The replacement MAY use an
existing controller or create one in the same transaction. The old policy
governs retirement of the old controller. The slot remains `H(R0)` in
both cases.

For example, a WOTS+C controller can verify one signature for all of Alice's
inputs, require a fresh public key and increment a counter. A replacement
could instead move the account to a two-of-three policy. Neither operation
requires moving the other coins or notifying senders.

The following example uses KAS, with `r = m = d = 1` and a fee of 0.01 KAS
per transaction. These amounts are illustrative.

| Transaction | Inputs | Outputs |
| --- | --- | --- |
| Open | Range 1, coin 100 | Controller 1, account 97.99, two ranges of 1 each |
| Pay Bob and rotate | Coin 20, account 97.99, controller 1 | Bob 12, change 7.99, account 97.99, next controller state 1 |

#### Rotating hashed Schnorr or ECDSA keys

Suppose Alice's signer supports Schnorr or ECDSA but lacks WOTS+C and
SLH-DSA support. She can still keep her active public key hidden between
spends. Her controller uses one of the public-key commitments from
[KCC-2](kcc-0002.md) Section 2.2.

| Scheme | Public key `P` | Commitment `Hash(P)` |
| --- | --- | --- |
| `p2pkh-schnorr/v1` | 32-byte x-only Schnorr key | Unkeyed BLAKE3 over the 32 bytes |
| `p2pkh-ecdsa/v1` | 33-byte compressed ECDSA key | Unkeyed BLAKE3 over the 33 bytes |

1. **Open.** Alice embeds `Hash(P0)` in `R0`. Opening reveals `R0`, so
   observers learn the key hash while `P0` stays private. The permanent
   slot is still `s = H(R0)`, using the P2SH BLAKE2b commitment.
2. **Pay Bob.** Alice derives a fresh key pair and verifies that the next
   controller commits to `Hash(P1)`. She signs the transaction, including
   that successor output, with the private key for `P0`. The `authorize`
   proof reveals `P0`, the signature and `Hash(P1)`. The controller checks
   the current key hash and signature and requires a single successor under
   `D` with the same scheme and a different key hash.
3. **Receive again.** Once the payment settles, `P0` can no longer authorize
   a spend. Alice's change, untouched coins and future exchange withdrawals
   all follow `Hash(P1)` at the same address. Her next spend reveals `P1`
   and installs `Hash(P2)`.

This offers **partial post-quantum protection**. A sufficiently fast quantum
attacker could still use the revealed public key to authorize a conflicting
spend before the rotation settles. If the transaction is dropped, the
exposed key remains active. Alice also needs to avoid key reuse and keep
future public keys private, including any extended public key from which
they can be derived.

### 6. Discovery and recovery

A wallet can reconstruct candidate addresses from its seed and the
deployment and controller parameters. For each slot it can look up coins by
script public key, the account by `(C,s)` and the controller by `D`. To find
a free range, find the greatest lower endpoint `a <= s` and check `s <= b`.

A deployment MUST make the state needed to reconstruct live programs
available to indexers. For example, an indexer can start at genesis, derive
each split from `claim`, read the new controller ID from `advance` and
retain the controller state published by the policy. A pruned snapshot of
P2SH commitments alone does not reveal the preimages.

Before signing, a wallet MUST verify the matching programs, IDs and outpoints
against a trusted or independently validated live UTXO view. Missing or
contradictory results MUST NOT be treated as permission to initialize or
reuse a key. Discovery across seed derivation gaps and recovery of pending
signatures depend on the wallet and controller policy.

## Rationale

### Why use ranges?

A newly issued Covenant ID depends on a funding outpoint. Making it the
receiving address would force Alice to fund her account before she could
tell the exchange where to send the first payment. Instead, Alice knows
`C` and `H(R0)` offline. The funding-dependent ID lives in the account,
where it can change without affecting the address.

Two payments have different outpoints. If either could independently
create an account, both could install the initial controller. A free range
gives both attempts a common input. Validators can check its availability
and the split using only the transaction and its spent UTXOs.

### Why can a slot open only once?

For each slot $x$, let $F(x)$ count the live ranges in $C$ containing $x$
and let $A(x)$ count the live accounts in $C$ for $x$. The invariant is

$$
F(x) + A(x) = 1.
$$

At genesis the ranges partition the namespace. A claim replaces one range
with a disjoint partition of the same slots into the claimed account and
the remaining ranges. Each account transition replaces one account with
exactly one account for the same slot. By KIP-20 lineage validation, no
other transaction can add outputs to this registry under the assumptions
below.

Thus two claims for the same slot from the same state must spend the same
range outpoint. At most one can succeed in an accepted history. After the
claim, no transition can put the slot back into a range. This is why the
account retains its minimum balance even when the owner spends all
available funds. Releasing the slot would let an old payment reset the
policy.

### Concurrency and storage

Claims in different ranges can proceed independently. If two different
slots share a range, the losing claimant locates the new range and rebuilds
the claim. Payments do not contend for account state. Outgoing transactions
from one account serialize on its account UTXO.

Starting with one range, `n` openings leave at most `n+1` ranges and exactly
`n` accounts. With one active controller UTXO per account this gives at most
`3n+1` live state UTXOs, excluding ordinary coins and retired controllers.
Each claim creates at most four outputs, independent of registry size.

## Backwards Compatibility

Existing senders can pay ordinary P2SH addresses. Spending and discovery
require KAA support. KAA introduces no consensus changes.

The `covenant-id/v1` scheme of KCC-2 checks participation
by a lineage. Every account and free range in this registry shares `C`.
Likewise, a coin at the receive script can participate in an unsigned
opening. Neither check alone proves the approval of a particular account.
An application such as [KCC-20](kcc-0020.md) needs an account-aware check
before it can use `(C,s)` as an owner. This proposal assigns no new
authority-scheme byte.

## Conformance Vectors

[conformance.json](kcc-xxxx/vectors/conformance.json) is authoritative
for automated testing. Byte strings are hexadecimal. The encoding fixtures
exercise serialization only. Their dummy programs do not implement KAA
and must never hold funds. Transition cases test the rules independently
of script execution.

### Programs and invocations

Use empty prefixes and suffixes `6a01f0` for Free, `6a01a0` for Account
and `6a01c0` for Receive. Set `r = m = d = 100000000`,
`f_max = 1000000` and `V = 10000000000`. Each genesis group contains only
output 0 of value `100000000`. Registry genesis uses outpoint `(00^32, 0)`
to create `Free(0,M)`. Controller genesis uses outpoint `(11^32, 7)` with
`R0 = 51`. Exponents denote byte repetition.

```text
C = d75115b3711a16307a2565ecefa67dd79cef579794578328bffd0c0b6054856c
s = ce57216285125006ec18197bd8184221cefa559bb0798410d99a5bba5b07cd1d
D = a4c0ba320c5457d756842b47f434f7f20e431b489f6415b9b302f8689315daa0
```

| Program | Expected P2SH commitment |
| --- | --- |
| `Free(0,M)` | `3fcd9d9e946edcce7b2ba7b989c099d9dfd811e760a6bc311ecf729f7c85d6e6` |
| `Receive(C,s)` | `7821a70ccfec88bf66d691cba44d9b60925dbbca4bd666993d831e1d94ad4621` |
| `Account(s,D)` | `b8a12429347354281aea43776b3334db3b2782e17da1e8401c7301011a79bb9b` |
| `Free(0,s-1)` | `1a879ed71cd6fd961a91534f7d952a613f2a53544d84d876c6f36b9dba9e5d7e` |
| `Free(s+1,M)` | `fbb053ae908bfc37afdfb39b6cc43e725177e82cc57ad0f43551f0d0488479f8` |

Dispatch tags use the first four bytes of KCC-1's unkeyed BLAKE3 hash of
the function signature. The argument column excludes the tag and final
redeem-script push.

| Call | Tag | Pushed arguments |
| --- | --- | --- |
| `claim(R0)` | `166f79b2` | `0151` |
| `fund(0,M)` | `7ae03000` | `20 00^32 20 ff^32` |
| `spend(1,D)` | `c1aadbe2` | `51 20 D` |
| `advance(2,D)` | `2a303ff5` | `52 20 D` |
| `authorize(1,false,abcd)` | `2fd094d6` | `51 00 02 abcd` |

### Splits and fees

Endpoints and slots in `splits` are decimal strings. An empty list means
a successful claim with no residual range. A null result means rejection.

| Range | Claim | Expected residuals |
| --- | --- | --- |
| [20,50] | 30 | [20,29], [31,50] |
| [20,50] | 20 | [21,50] |
| [20,50] | 50 | [20,49] |
| [30,30] | 30 | None |
| [20,50] | 19 or 51 | Reject |
| [50,20] | 30 | Reject |
| [0,1] | 0 | [1,1] |
| [M-1,M] | M | [M-1,M-1] |
| [254,257] | 255 | [254,254], [256,257] |
| [254,257] | 256 | [254,255], [257,257] |

| Residual count | Sponsor | Account value | Fee | Result |
| --- | --- | --- | --- | --- |
| 2 | 0 | 9799000000 | 1000000 | Accept |
| 2 | 0 | 9798999999 | 1000001 | Reject |
| 2 | 3000000 | 9799000000 | 4000000 | Accept |
| 2 | 3000000 | 9798999999 | 4000001 | Reject |
| 1 | 0 | 9899000000 | 1000000 | Accept |
| 0 | 0 | 9999000000 | 1000000 | Accept |

### Transition checks

Each case overrides only the indicated fields of its group's `base`.
Assume all omitted checks pass. The symbols `C2`, `s2` and `D2` denote
distinct alternatives to the corresponding values above.

- **Claim.** Accept the four-output opening of Section 4 with the first
  funding row. Reject each of the following changes independently. The
  range is already spent, `fund` runs at input 2, input 0 authorizes
  controller genesis, the account is unbound, the controller hash differs,
  the residuals differ, or a fifth output is present.
- **Spend.** Accept a rotation using coin input 0, account input 1 and
  controller input 2 with the calls above. Reject a different registry,
  slot or controller input lineage, approval of input 0, failed authorization,
  zero or two account successors, a changed successor slot, two controller
  successors, or a change to `D2` with the replacement flag clear. Accept
  an authorized move to a verified `D2` with the flag set and no successor
  under the retiring controller.

## Security Considerations

The uniqueness argument assumes a verified genesis, binding P2SH and
Covenant ID commitments, correct enforcement of the transition rules and
single spending of live outpoints. A false genesis with overlapping ranges
would invalidate the argument. A wallet must also know which deployment
its address belongs to.

A third party who learns `R0` can trigger opening earlier than the owner
intended, including the permitted fee and reserve costs. A wallet MUST
resolve the actual accepted controller ID before signing. An initializer
can choose a different funding outpoint. A controller that lets the
initializer choose its owner would make permissionless opening unsafe.

Controller code is a separate trust boundary. The range validates a
commitment to a program and cannot establish that the program protects
the owner's funds. In particular, a controller MUST NOT accept an
unrestricted co-spend path as approval. Authorization MUST bind the
intended effects even if a third party can alter unsigned witness data.

With a one-time signature policy, the wallet MUST prevent different
transactions from being signed with the same key, including across accounts,
networks, devices, retries, restores and reorganizations. It SHOULD persist the
signed transaction for rebroadcast. If prior use is uncertain, the wallet MUST
NOT sign again with that key. Seeing the previous controller on chain does
not rule out a pending or abandoned signature.

An indexer can omit payments or return stale state. Valid script preimages
alone prove neither completeness nor freshness. Contention for a particular
range can delay opening, and unused accounts leave persistent state.
A deployment needs to evaluate its reserves, script costs, storage mass
and contention under the target network's rules.

## Copyright

Copyright and related rights waived via [CC0](LICENSE.md).
