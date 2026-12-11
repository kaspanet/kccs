// Generator of the conformance vectors for the KCC "Deployed Purpose 45
// Multisig Layout". Copyright and related rights waived via CC0.

//! Every value written here is rusty-kaspa v2.1.0's own.
//!
//! Each group is imported into an in-memory `Wallet` through
//! `import_multisig_with_mnemonic`, once per member, as the wallet's CLI
//! does. The key order, each member's cosigner index and the addresses are
//! read back from that wallet.
//!
//! Beside each wallet address the generator writes the steps that lead to
//! it: every cosigner's child key, the redeem script and its hash, made with
//! rusty-kaspa's key managers and script builders. It then checks that those
//! steps end at the address the wallet gave, and stops if they do not.
//!
//! The `ecdsa` entries are address-level only: rusty-kaspa 2.1.0's wallet
//! does not create an account with that flag, so they come from its address
//! function, `create_address`, called with `ecdsa` set.
//!
//! Run: `cargo run --release > conformance.json`.

use std::sync::Arc;

use kaspa_addresses::Prefix;
use kaspa_bip32::{ExtendedPublicKey, Prefix as KeyPrefix};
use kaspa_consensus_core::network::{NetworkId, NetworkType};
use kaspa_txscript::{
    extract_script_pub_key_address, multisig_redeem_script, multisig_redeem_script_ecdsa,
    pay_to_script_hash_script,
};
use kaspa_wallet_core::account::variants::multisig::{Payload, MULTISIG_ACCOUNT_KIND};
use kaspa_wallet_core::derivation::{create_address, create_xpub_from_mnemonic};
use kaspa_wallet_core::prelude::*;
use kaspa_wallet_keys::derivation::gen1::WalletDerivationManager;
use kaspa_wallet_keys::derivation::traits::WalletDerivationManagerTrait;
use serde_json::{json, Value};

const COMMIT: &str = "01b532e8b553523216471682649693af92f0fd16";

/// BIP39's published test mnemonics (Trezor's vectors), empty passphrase.
const MNEMONICS: [&str; 5] = [
    "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about",
    "legal winner thank year wave sausage worth useful legal winner thank yellow",
    "letter advice cage absurd amount doctor acoustic avoid letter advice cage above",
    "zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo wrong",
    "jelly better achieve collect unaware mountain thought cargo oxygen act hood bridge",
];

/// Threshold and member mnemonics (indexes into `MNEMONICS`).
const GROUPS: [(u16, &[usize]); 6] = [
    (1, &[0]),
    (1, &[0, 1]),
    (2, &[0, 1]),
    (2, &[0, 1, 2]),
    (3, &[0, 1, 2, 3, 4]),
    (5, &[0, 1, 2, 3, 4]),
];

/// Addresses per chain written for each member.
const DEPTH: u32 = 2;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

type Xpub = ExtendedPublicKey<secp256k1::PublicKey>;

async fn account_key(words: &str) -> Xpub {
    create_xpub_from_mnemonic(words, MULTISIG_ACCOUNT_KIND.into(), 0)
        .await
        .expect("rusty-kaspa derives the account key")
}

/// The steps from the account keys, in the wallet's stored order, to one
/// address, with rusty-kaspa's own key managers and script builders.
fn steps(
    required: u16,
    stored: &[Xpub],
    cosigner: u32,
    change: bool,
    index: u32,
    prefix: Prefix,
) -> Value {
    let keys: Vec<secp256k1::PublicKey> = stored
        .iter()
        .map(|xpub| {
            let manager =
                WalletDerivationManager::from_extended_public_key(xpub.clone(), Some(cosigner))
                    .expect("manager");
            let chain = if change {
                manager.change_pubkey_manager()
            } else {
                manager.receive_pubkey_manager()
            };
            chain.derive_pubkey(index).expect("child key")
        })
        .collect();
    let compressed: Vec<String> = keys.iter().map(|k| hex(&k.serialize())).collect();
    let schnorr_address = create_address(
        required.into(),
        keys.clone(),
        prefix,
        false,
        Some(MULTISIG_ACCOUNT_KIND.into()),
    )
    .expect("address");
    let ecdsa_address = create_address(
        required.into(),
        keys.clone(),
        prefix,
        true,
        Some(MULTISIG_ACCOUNT_KIND.into()),
    )
    .expect("address");

    let mut out = json!({
        "path": format!("m/45'/111111'/0'/{cosigner}/{}/{index}", u8::from(change)),
        "child_keys_compressed": compressed,
        "address": schnorr_address.to_string(),
        "ecdsa": { "address": ecdsa_address.to_string() },
    });
    if keys.len() > 1 {
        let script = multisig_redeem_script(
            keys.iter().map(|k| k.x_only_public_key().0.serialize()),
            required.into(),
        )
        .expect("script");
        let spk = pay_to_script_hash_script(&script);
        let from_script =
            extract_script_pub_key_address(&spk, prefix).expect("address of the script");
        assert_eq!(
            from_script, schnorr_address,
            "the script's address is the address function's"
        );
        out["redeem_script"] = json!(hex(&script));
        out["script_public_key"] = json!(hex(spk.script()));

        let script =
            multisig_redeem_script_ecdsa(keys.iter().map(|k| k.serialize()), required.into())
                .expect("script");
        let spk = pay_to_script_hash_script(&script);
        let from_script =
            extract_script_pub_key_address(&spk, prefix).expect("address of the script");
        assert_eq!(
            from_script, ecdsa_address,
            "the ecdsa script's address is the address function's"
        );
        out["ecdsa"]["redeem_script"] = json!(hex(&script));
        out["ecdsa"]["script_public_key"] = json!(hex(spk.script()));
    }
    out
}

/// One member's wallet of one group: what rusty-kaspa stores and shows.
async fn import(
    network: NetworkId,
    required: u16,
    members: &[usize],
    me: usize,
    kpubs: &[String],
) -> (Vec<Xpub>, u8, Vec<String>, Vec<String>) {
    let store = Wallet::resident_store().expect("resident store");
    let wallet = Arc::new(Wallet::try_new(store, None, Some(network)).expect("wallet"));
    let secret = Secret::from("vectors");
    wallet
        .create_wallet(
            &secret,
            WalletCreateArgs::new(None, None, EncryptionKind::XChaCha20Poly1305, None, true),
        )
        .await
        .expect("wallet storage");
    let mnemonic = Mnemonic::new(MNEMONICS[me], Language::English).expect("mnemonic");
    let others: Vec<String> = members
        .iter()
        .filter(|&&j| j != me)
        .map(|&j| kpubs[j].clone())
        .collect();
    let account = wallet
        .import_multisig_with_mnemonic(&secret, vec![(mnemonic, None)], required, others)
        .await
        .expect("rusty-kaspa imports the group");
    let payload = Payload::try_load(&account.to_storage().expect("storage")).expect("payload");
    let stored: Vec<Xpub> = payload.xpub_keys.iter().cloned().collect();
    let derivation = account
        .clone()
        .as_derivation_capable()
        .expect("derivation capable")
        .derivation();
    let receive = derivation
        .receive_address_manager()
        .get_range_with_args(0..DEPTH, false)
        .expect("receive");
    let change = derivation
        .change_address_manager()
        .get_range_with_args(0..DEPTH, false)
        .expect("change");
    wallet.close().await.ok();
    (
        stored,
        payload
            .cosigner_index
            .expect("a member has a cosigner index"),
        receive.iter().map(|a| a.to_string()).collect(),
        change.iter().map(|a| a.to_string()).collect(),
    )
}

#[tokio::main]
async fn main() {
    let mainnet = NetworkId::new(NetworkType::Mainnet);
    let testnet = NetworkId::with_suffix(NetworkType::Testnet, 10);

    let mut accounts = Vec::new();
    let mut kpubs = Vec::new();
    let mut account_keys = Vec::new();
    for (i, words) in MNEMONICS.iter().enumerate() {
        let key = account_key(words).await;
        let xpub = key.to_string(Some(KeyPrefix::XPUB));
        let kpub = key.to_string(Some(KeyPrefix::KPUB));
        // The 78 bytes both strings encode: 4 of version, then the 74 the
        // cosigner order is read from.
        let raw = bs58::decode(&xpub)
            .with_check(None)
            .into_vec()
            .expect("base58check");
        let raw_k = bs58::decode(&kpub)
            .with_check(None)
            .into_vec()
            .expect("base58check");
        assert_eq!(raw.len(), 78);
        assert_eq!(
            raw[4..],
            raw_k[4..],
            "one key, two prefixes, the same 74 bytes"
        );
        account_keys.push(json!({
            "mnemonic": i,
            "xpub": xpub,
            "kpub": kpub,
            "payload": hex(&raw[4..]),
        }));
        kpubs.push(kpub);
        accounts.push(key);
    }

    // The order: the strings sorted as text, and the 74 bytes sorted as
    // bytes, must agree under one prefix.
    let mut by_text: Vec<usize> = (0..MNEMONICS.len()).collect();
    by_text.sort_by(|&a, &b| kpubs[a].cmp(&kpubs[b]));
    let mut by_bytes: Vec<usize> = (0..MNEMONICS.len()).collect();
    let payload = |i: usize| {
        bs58::decode(&kpubs[i])
            .with_check(None)
            .into_vec()
            .expect("base58check")[4..]
            .to_vec()
    };
    by_bytes.sort_by(|&a, &b| payload(a).cmp(&payload(b)));
    assert_eq!(
        by_text, by_bytes,
        "text order is byte order under one prefix"
    );
    let mut by_xpub: Vec<usize> = (0..MNEMONICS.len()).collect();
    let xpubs: Vec<String> = accounts
        .iter()
        .map(|k| k.to_string(Some(KeyPrefix::XPUB)))
        .collect();
    by_xpub.sort_by(|&a, &b| xpubs[a].cmp(&xpubs[b]));
    assert_eq!(
        by_text, by_xpub,
        "the order does not depend on which one prefix"
    );

    let mut groups = Vec::new();
    for (required, members) in GROUPS {
        let mut wallets = Vec::new();
        let mut order: Option<Vec<Xpub>> = None;
        for &me in members {
            let (stored, cosigner, receive, change) =
                import(mainnet, required, members, me, &kpubs).await;
            match &order {
                None => order = Some(stored.clone()),
                Some(o) => assert_eq!(o, &stored, "every member's wallet stores one order"),
            }
            assert_eq!(
                stored[usize::from(cosigner)],
                accounts[me],
                "a member's cosigner index is its own key's place in the order"
            );
            let mut addresses = Vec::new();
            for (change_chain, list) in [(false, &receive), (true, &change)] {
                for (index, address) in list.iter().enumerate() {
                    let s = steps(
                        required,
                        &stored,
                        cosigner.into(),
                        change_chain,
                        index as u32,
                        Prefix::Mainnet,
                    );
                    assert_eq!(
                        s["address"],
                        json!(address),
                        "the steps end at the wallet's address"
                    );
                    addresses.push(s);
                }
            }
            wallets
                .push(json!({ "member": me, "cosigner_index": cosigner, "addresses": addresses }));
        }
        let order = order.expect("at least one member");
        // The stored order is the text order of the members' keys.
        let mut expected: Vec<usize> = members.to_vec();
        expected.sort_by(|&a, &b| kpubs[a].cmp(&kpubs[b]));
        let stored_members: Vec<usize> = order
            .iter()
            .map(|k| {
                accounts
                    .iter()
                    .position(|a| a == k)
                    .expect("a member's key")
            })
            .collect();
        assert_eq!(
            stored_members, expected,
            "the wallet's order is the text order"
        );
        groups.push(json!({
            "required": required,
            "total": members.len(),
            "members": members,
            "cosigner_order": stored_members,
            "wallets": wallets,
        }));
    }

    // Testnet: the same account path, coin type 111111 included, so the
    // same keys; only the address prefix changes.
    let members: &[usize] = &[0, 1, 2];
    let (stored, cosigner, receive, _change) = import(testnet, 2, members, 0, &kpubs).await;
    let main_steps = steps(2, &stored, cosigner.into(), false, 0, Prefix::Mainnet);
    let test_steps = steps(2, &stored, cosigner.into(), false, 0, Prefix::Testnet);
    assert_eq!(
        test_steps["address"],
        json!(receive[0]),
        "the steps end at the testnet wallet's address"
    );
    assert_eq!(
        main_steps["redeem_script"], test_steps["redeem_script"],
        "one script on both networks"
    );
    let testnet_case = json!({
        "network": "testnet-10",
        "required": 2,
        "members": members,
        "member": 0,
        "cosigner_index": cosigner,
        "address": test_steps,
    });

    // Numbers above 16: the script writes them as a one-byte push, not as
    // an opcode. Twenty keys of one account, which is not a wallet group:
    // only the script's encoding is shown.
    let manager = WalletDerivationManager::from_extended_public_key(accounts[0].clone(), Some(0))
        .expect("manager");
    let twenty: Vec<secp256k1::PublicKey> = (0..20)
        .map(|i| {
            manager
                .receive_pubkey_manager()
                .derive_pubkey(i)
                .expect("child key")
        })
        .collect();
    let script = multisig_redeem_script(
        twenty.iter().map(|k| k.x_only_public_key().0.serialize()),
        17,
    )
    .expect("script");
    let address = create_address(
        17,
        twenty.clone(),
        Prefix::Mainnet,
        false,
        Some(MULTISIG_ACCOUNT_KIND.into()),
    )
    .expect("address");
    assert_eq!(
        extract_script_pub_key_address(&pay_to_script_hash_script(&script), Prefix::Mainnet)
            .expect("address"),
        address
    );
    let large_numbers = json!({
        "note": "Not a wallet group: twenty child keys of one account key, to show how the script writes 17 and 20.",
        "required": 17,
        "total": 20,
        "child_keys_compressed": twenty.iter().map(|k| hex(&k.serialize())).collect::<Vec<_>>(),
        "redeem_script": hex(&script),
        "redeem_script_first_bytes": hex(&script[..2]),
        "redeem_script_last_bytes": hex(&script[script.len() - 3..]),
        "address": address.to_string(),
    });

    let out: Value = json!({
        "kcc": "?",
        "format_version": 1,
        "source": {
            "repository": "kaspanet/rusty-kaspa",
            "version": "v2.1.0",
            "commit": COMMIT,
            "wallet_entry": "kaspa_wallet_core::wallet::Wallet::import_multisig_with_mnemonic",
            "address_entry": "kaspa_wallet_core::derivation::create_address",
        },
        "byte_string_format": "All byte strings are lowercase hexadecimal without a 0x prefix.",
        "scope": "Keys, scripts and addresses only. No transaction is built, signed or submitted. The values under an ecdsa key come from the address function with its ecdsa argument set: rusty-kaspa v2.1.0's wallet does not create or sign for such an account.",
        "network": "mainnet",
        "account_path": "m/45'/111111'/0'",
        "mnemonics": MNEMONICS,
        "account_keys": account_keys,
        "cosigner_order_of_all_keys": by_text,
        "groups": groups,
        "testnet": testnet_case,
        "numbers_above_16": large_numbers,
    });
    println!("{}", serde_json::to_string_pretty(&out).expect("json"));
}
