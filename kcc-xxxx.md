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
    - [Range checks](#range-checks)
    - [Funding from one or more deposits](#funding-from-one-or-more-deposits)
    - [Value limits and sponsorship](#value-limits-and-sponsorship)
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
receive payments and combine them to open the account. Each free-range
UTXO in a shared covenant represents an interval of available identifiers.
Opening consumes the range containing the identifier, so the same account can
open only once. A single transaction can then rotate the signing key or
replace the controller for every payment to that address, including payments
the transaction leaves unspent.

## Motivation

If a receiving address commits directly to a one-time signing key, all
payments to that address share the same key. After the first spend,
spending any remaining or newly received coins would require key reuse.

KAA allows a wallet to rotate the signing key for all coins at a permanent
pay-to-script-hash (P2SH) address. Senders can reuse the address, for example
for recurring exchange withdrawals, without tracking key rotations.

To receive funds before account initialization, the wallet needs to derive
the address independently of the funding outpoint. Initialization must also
be unique so that a later payment cannot reinstall the initial key.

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
`Free`, `Account` and `Receive`, and the following three parameters.

| Parameter | Meaning | Allowed values |
| --- | --- | --- |
| `r_max` | Maximum net increase in the value held by free ranges per claim | Nonnegative |
| `f_max` | Maximum opening fee contribution from all deposits combined | Nonnegative |
| `max_funding_inputs` | Maximum number of deposits per opening, excluding the sponsor | Positive integer |

The RECOMMENDED initial value of `max_funding_inputs` is 16. The programs
MUST enforce the limits in Section 4. Wallets MAY select any consensus-valid
output values consistent with those limits and the controller policy.
KAA imposes no fixed range value, minimum account balance or fixed
controller balance.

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
kind. All checks refer to the actual transaction and spent UTXOs. When
checking another input's invocation, a program MUST verify the canonical
KCC-1 invocation, including its dispatch tag, against that input's actual
signature script. Each continuation check MUST verify the complete script
public key, Covenant ID and authorizing input. Continuation counts are local
to the authorizing input, using the KIP-20 authorized-output context. Even
when several accounts under `C` participate, each validates its own transition.
There is no shared transition under KCC-1 Section 3.8.1.

### 2. Registry genesis

Let `M = 2^256 - 1`. Slots and interval endpoints are unsigned integers
encoded as 32 bytes, most significant byte first. Comparisons MUST use all
32 bytes. A valid range has `0 <= a <= b <= M`. For example, a script can
compare the bytes lexicographically, treating each byte as unsigned.

Before using a registry, a wallet MUST verify that the complete KIP-20
genesis group for its nonzero ID `C` consists of `Free` outputs whose
intervals partition `[0,M]` exactly. It MUST verify the scripts and
recompute `C` from the authorizing outpoint and the ordered group using
the actual value of each output. A single `Free(0,M)` suffices. A deployment
MAY start with several disjoint ranges to allow concurrent claims from the
outset.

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

Opening consumes the live `Free(a,b)` containing `s`, followed by `n`
deposits and at most one external sponsor input. A deposit is an unbound
coin at `P2SH(Receive(C,s))`. The sponsor can supplement the deposits or
fund the entire opening. Neither case requires a signature from the
initial controller.

Let `k` be the number of nonempty residual ranges. A group with count
zero occupies no positions in the transaction.

| Position | Contents | Binding |
| --- | --- | --- |
| Input 0 | `Free(a,b)` of value `R` | `C` |
| Inputs 1 through `n` | Deposits of total value `F` | Unbound |
| Input `n+1` (optional) | Sponsor of value `E` | Unbound if input 1, otherwise as permitted by its script |
| Output 0 | `P2SH(R0)` of value `B` | Genesis of `D` from input 1 |
| Output 1 | `Account(s,D)` of value `A` | Continuation of `C` from input 0 |
| Outputs 2 through `k+1` | Residual ranges in ascending order, of total value `R'` | Continuations of `C` from input 0 |
| Output `k+2` (optional) | Sponsor change of value `X` | Unbound |

#### Range checks

`claim` MUST run at input 0 and require an unbound input 1. It MUST
compute `s = H(R0)`, require `a <= s <= b` and enforce the following
input layout using the spent UTXOs.

1. Reconstruct the expected deposit script public key `P2SH(Receive(C,s))`.
   The last input is the sponsor if and only if its script public key
   differs from this value. A matching input always counts as a deposit.
2. Set `n` to the number of inputs after input 0, less one if a sponsor
   is present. Require `0 <= n <= max_funding_inputs`.
3. If `n > 0`, require input 1 to have the expected deposit script public
   key and invoke `fund(a,b)`. That input validates the remaining deposits.
   If `n = 0`, input 1 is the sole sponsor and `F = 0`.

`claim` MUST enforce the output layout above, including exactly the
following residual ranges, in order.

1. If `a < s`, produce `Free(a,s-1)`.
2. If `s < b`, produce `Free(s+1,b)`.

Implementations MUST test the inequalities before subtracting or adding.
A singleton leaves no ranges and `R' = 0`. Input 0 MUST authorize exactly
`1 + k` continuations. The transaction MUST have exactly `2 + k` outputs
unless it includes sponsor change, in which case it MUST have `3 + k`.

If output `k+2` exists, `claim` MUST require a sponsor input, an unbound
change output (`OpOutputAuthorizingInput(k+2) == -1`) and `X <= E`. The
binding check excludes the change output from the controller genesis
group. Set `E = 0` when there is no sponsor and `X = 0` when there is no
change output.

For example, claiming slot 30 in `[20,50]` leaves `[20,29]` and `[31,50]`.
The account occupies the missing slot and names the controller created in
the same transaction. This example includes sponsor change.

```mermaid
flowchart TD
    F["Free(20,50)"] --> T["Claim 30"]
    P["Deposits"] --> T
    S["Sponsor input"] --> T
    T --> D["Controller D"]
    T --> A["Account(30,D)"]
    T --> L["Free(20,29)"]
    T --> R["Free(31,50)"]
    T --> X["Sponsor change"]
```

The range MUST inspect output 0's binding directly, require authorizing
input 1 and require a nonzero `D` distinct from `C`. KIP-20 excludes genesis
outputs from `OpAuthOutputCount`. The builder can compute

```text
D = covenant_id(input[1].previous_outpoint, [(0, output[0])])
```

before constructing output 1. The KIP-20 hash includes the value `B` and
excludes the binding itself. Changing `B` or the outpoint of input 1 changes
`D` while leaving the address intact.

Anyone who knows `R0` can submit a claim and choose the initial allocation
between the account and controller. A controller MUST support every
consensus-valid initial balance unless `claim` enforces its balance
restrictions at opening. A check performed only when spending the
controller cannot prevent an unusable initial state.

#### Funding from one or more deposits

Each deposit consumed by the opening MUST invoke `fund(a,b)`. The program
MUST determine its role from its own input index and reject indices outside
`1..max_funding_inputs` inclusive. These roles apply to unbound coins and
are independent of the registry's Covenant ID.

**Input 1 (leader).** The leader MUST authenticate input 0 as
`P2SH(Free(a,b))` under its own `C`. It MUST authenticate output 1 as
`P2SH(Account(s,D))` under the same `C`, authorized by input 0, using its
own `s` and output 0's `D`. The range script binds the claimed slot to `R0`.

The leader MUST derive `n` by comparing the last input's script public
key with its own and applying the same rule as `claim`. It MUST check
`1 <= n <= max_funding_inputs` before scanning inputs 1 through `n`.
Each of these inputs MUST be unbound and match the leader's full script
public key. The leader MUST compute `F` by summing their spent values
exactly once, including its own. This excludes the sponsor and rejects
any additional or misplaced sponsor input.

**Later deposits (delegators).** Each delegator MUST verify that input 1
is unbound, has the same script public key as the delegator and invokes
`fund(a,b)` with the same endpoints. This guarantees that the leader
counts the delegator's value. Only the leader scans the deposits, so
the total number of input checks is linear.

#### Value limits and sponsorship

All amount checks MUST use actual input and output values and checked
arithmetic. Sponsor change is excluded from `A`, `B` and `R'`. The range
script MUST enforce the following limit on every claim.

```text
R' - R <= r_max
```

The difference can be negative. For example, replacing a 10 KAS range
with two 1 KAS ranges releases 8 KAS toward the opening. This surplus
subsidizes the new claimant. The protocol provides no refund to the
previous claimant.

The leader MUST enforce the following inequality once for all deposits.

```text
A + B + R' >= F + R - f_max
```

The range script MUST independently require `A + B + R' >= R - f_max`.
This covers fully sponsored openings, where `F = 0` and no leader runs.

The sponsor contributes `E - X` net. The resulting fee and the combined
value retained by the account and controller satisfy

```text
fee = F + R + E - (A + B + R' + X)
fee <= f_max + (E - X)
A + B >= F - f_max - r_max
```

Both limits apply once per opening. The sponsor's own script governs
authorization of its input. KAA does not constrain the change destination
or require a particular signature hash type. A sponsor can verify the
change amount and destination and sign with `SIGHASH_ALL` to commit to
all outputs.

### 5. Spending and changing policy

The account and controller are spent together. Each coin spent alongside
them checks the same account. A transaction MAY spend just the account
and controller, for example to change policy.

1. **Coin.** `spend(i,D)` MUST require input `i` to carry `C` and have
   exactly `P2SH(Account(s,D))` for the coin's own `s`. Multiple coins can
   refer to the same account input.
2. **Account.** `advance(j,D_next)` at input `i` MUST require input `j` to
   carry the current `D`. It MUST verify that the `authorize` invocation
   names `i` and sets its replacement flag to `D_next != D`. It MUST require
   exactly one continuation authorized by `i`, with `Account(s,D_next)`
   under `C`. The next ID MUST be nonzero and distinct from `C`. The account
   MUST NOT permit closure or release its slot.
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

For example, a WOTS+C controller can verify one signature for all inputs
of an account, require a fresh public key and increment a counter. A replacement
could instead move the account to a two-of-three policy. Neither operation
requires moving the other coins or notifying senders.

In the following example, `r_max = 1` KAS and `f_max = 0.01` KAS. The
sponsor contributes 1 KAS and receives 0.97 KAS in change, covering
0.03 KAS of the 0.04 KAS opening fee. The next transaction pays a fee
of 0.01 KAS.

| Transaction | Inputs | Outputs |
| --- | --- | --- |
| Open | Range 1, deposits 60 and 40, sponsor 1 | Controller 1, account 97.99, ranges 0.75 and 1.25, sponsor change 0.97 |
| Pay and rotate | Coin 20, account 97.99, controller 1 | Recipient 12, change 7.99, account 97.99, next controller state 1 |

#### Rotating hashed Schnorr or ECDSA keys

For signers without WOTS+C or SLH-DSA support, a controller can keep the
active Schnorr or ECDSA public key hidden between spends by rotating the
public-key commitment defined in [KCC-2](kcc-0002.md) Section 2.2.

| Scheme | Public key `P` | Commitment `Hash(P)` |
| --- | --- | --- |
| `p2pkh-schnorr/v1` | 32-byte x-only Schnorr key | Unkeyed BLAKE3 over the 32 bytes |
| `p2pkh-ecdsa/v1` | 33-byte compressed ECDSA key | Unkeyed BLAKE3 over the 33 bytes |

1. **Initialization.** The initial controller script `R0` contains
   `Hash(P0)`. Opening reveals `R0` while keeping `P0` hidden. The permanent
   slot is `s = H(R0)`, using the P2SH BLAKE2b commitment.
2. **Payment and rotation.** The wallet derives a fresh key pair and verifies
   that the successor controller commits to `Hash(P1)`. The signature under
   `P0` covers the transaction, including the successor output. The
   `authorize` proof reveals `P0`, the signature and `Hash(P1)`. The controller checks
   the current key hash and signature and requires a single successor under
   `D` with the same scheme and a different key hash.
3. **Subsequent payments.** Once the rotation settles, `P0` can no longer
   authorize a spend. The controller commitment `Hash(P1)` applies to change,
   unspent coins and future payments to the same address. The next spend
   reveals `P1` and installs `Hash(P2)`.

Key rotation provides partial post-quantum protection. A sufficiently fast quantum
attacker could still use the revealed public key to authorize a conflicting
spend before the rotation settles. If the transaction is dropped, the
exposed key remains active. Protection between spends depends on avoiding
key reuse and keeping future public keys private, including any extended
public key from which they can be derived.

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

### Offline address derivation and range claims

The controller's Covenant ID depends on the funding outpoint. Including
that ID in the receiving address would require funding before address
derivation. KAA stores the controller ID in the account UTXO. The wallet
can derive the address offline from `C` and `H(R0)`.

Two payments have different outpoints. If either could independently
create an account, both could install the initial controller. A free range
gives both attempts a common input. Validators can check its availability
and the split using only the transaction and its spent UTXOs.

### Authenticating deposits and ranges

`Free` identifies the sponsor by reconstructing `Receive(C,s)`, while
`Receive` authenticates `Free(a,b)`. A deployment can avoid a circular
dependency by embedding the KCC-1 template hash of `Free` in `Receive`.
The `Free` program stores the portions of the receive template on either
side of that hash. During a claim it computes the hash from its own
authenticated template and inserts it when reconstructing `Receive(C,s)`.

### Uniqueness of account initialization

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
claim, no transition can put the slot back into a range. The requirement
to create exactly one successor preserves the account independently of
its balance. Releasing the slot would let an old payment reset the policy.

### Concurrency and UTXO count

Claims in different ranges can proceed independently. If two different
slots share a range, the losing claimant locates the new range and rebuilds
the claim. Payments do not contend for account state. Outgoing transactions
from one account serialize on its account UTXO.

Starting with one range, `n` openings leave at most `n+1` ranges and exactly
`n` accounts. With one active controller UTXO per account this gives at most
`3n+1` live state UTXOs, excluding ordinary coins and retired controllers.
Each claim creates at most five outputs, including sponsor change,
independent of registry size.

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
and `6a01c0` for Receive. Set `r_max = 100000000`,
`f_max = 1000000` and `max_funding_inputs = 16`. Each genesis group contains
only output 0 of value `100000000`. Registry genesis uses outpoint `(00^32, 0)`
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

### Range splits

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

### Funding limits

The `funding` cases test the amount checks independently of input selection.
The base case combines deposits of 6000000000 and 4000000000 sompi, with
no sponsor or change. The consumed range and controller each carry 100000000 sompi.
The residual ranges carry 75000000 and 125000000 sompi. Each row changes
only the indicated amounts from this base and specifies the account value
and resulting fee. Commas separate distinct UTXO values.

| Case | Changes from base | Account value | Fee | Result |
| --- | --- | --- | --- | --- |
| two-deposits | None | 9799000000 | 1000000 | Accept |
| fee-over | None | 9798999999 | 1000001 | Reject |
| single-deposit | One deposit of 10000000000 | 9799000000 | 1000000 | Accept |
| sponsored-fee | Sponsor 3000000 | 9799000000 | 4000000 | Accept |
| sponsored-fee-over | Sponsor 3000000 | 9798999999 | 4000001 | Reject |
| sponsor-change | Sponsor 100000000, change 97000000 | 9799000000 | 4000000 | Accept |
| sponsor-change-fee-over | Sponsor 100000000, change 97000000 | 9798999999 | 4000001 | Reject |
| full-change | Sponsor 100000000, change 100000000 | 9799000000 | 1000000 | Accept |
| excess-change | Sponsor 100000000, change 100000001 | 9799000000 | 999999 | Reject |
| reserve-over | Ranges 75000000, 125000001 | 9798999999 | 1000000 | Reject |
| endpoint | One range 100000000 and controller 50000000 | 9949000000 | 1000000 | Accept |
| singleton | No residual ranges | 9999000000 | 1000000 | Accept |
| surplus | Consumed range 1000000000 and two ranges of 100000000 | 10699000000 | 1000000 | Accept |
| sponsor-only | Same ranges as surplus, no deposits, sponsor 3000000 | 699000000 | 4000000 | Accept |
| sponsor-only-change | Same ranges as surplus, no deposits, sponsor 100000000, change 97000000 | 699000000 | 4000000 | Accept |
| sponsor-only-over | Same ranges as surplus, no deposits, sponsor 3000000 | 698999999 | 4000001 | Reject |
| small-account | Deposits 100000000, 150000000 | 49000000 | 1000000 | Accept |

### Transition checks

Each case overrides only the indicated fields of its group's `base`.
Assume all omitted checks pass. The symbols `C2`, `s2` and `D2` denote
distinct alternatives to the corresponding values above.

- **Claim.** Accept a four-output opening with two deposits and two residual ranges.
  Reject a spent range, controller genesis authorized by input 0 or 2,
  an unbound account, a different controller hash, incorrect residual
  ranges or a fifth output without a sponsor.
- **Sponsorship.** Accept a single sponsor alone or after two deposits,
  with or without a fifth, unbound change output. Reject two sponsors,
  a sponsor before or between deposits, bound change or two change outputs.
- **Funding inputs.** The `funding_inputs` list starts at input 1. Accept
  16 deposits alone or with a final sponsor and change. Reject an empty
  list, 17 deposits or a leader using `spend` followed by `fund`.
  With a valid leader, reject a second `fund` input for a different
  slot (`other-slot`), different endpoints (`other-bounds`) or a matching
  coin carrying a covenant binding (`bound`).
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
can choose a different funding outpoint or controller value. Neither
choice may affect who controls the funds.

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

## Copyright

Copyright and related rights waived via [CC0](LICENSE.md).
