// Cross-check: the Go wallet's own library derives the account keys and
// addresses of the vectors' groups. Copyright and related rights waived via
// CC0.
//
// Run from this folder: go run . ../vectors/conformance.json
package main

import (
	"encoding/json"
	"fmt"
	"os"
	"sort"

	"github.com/kaspanet/kaspad/cmd/kaspawallet/libkaspawallet"
	"github.com/kaspanet/kaspad/domain/dagconfig"
)

type vectors struct {
	Mnemonics   []string `json:"mnemonics"`
	AccountKeys []struct {
		Kpub string `json:"kpub"`
	} `json:"account_keys"`
	Groups []struct {
		Required uint32 `json:"required"`
		Members  []int  `json:"members"`
		Wallets  []struct {
			Addresses []struct {
				Path    string `json:"path"`
				Address string `json:"address"`
				Ecdsa   struct {
					Address string `json:"address"`
				} `json:"ecdsa"`
			} `json:"addresses"`
		} `json:"wallets"`
	} `json:"groups"`
}

func main() {
	raw, err := os.ReadFile(os.Args[1])
	if err != nil {
		panic(err)
	}
	var v vectors
	if err := json.Unmarshal(raw, &v); err != nil {
		panic(err)
	}
	params := &dagconfig.MainnetParams
	kpubs := make([]string, len(v.Mnemonics))
	for i, m := range v.Mnemonics {
		k, err := libkaspawallet.MasterPublicKeyFromMnemonic(params, m, true)
		if err != nil {
			panic(err)
		}
		kpubs[i] = k
		if k != v.AccountKeys[i].Kpub {
			fmt.Printf("ACCOUNT KEY %d DIFFERS\n go: %s\n rk: %s\n", i, k, v.AccountKeys[i].Kpub)
			os.Exit(1)
		}
	}
	fmt.Printf("%d account keys agree\n", len(kpubs))
	checked, skipped := 0, 0
	for _, g := range v.Groups {
		keys := make([]string, len(g.Members))
		for i, m := range g.Members {
			keys[i] = kpubs[m]
		}
		sort.Strings(keys)
		for _, w := range g.Wallets {
			for _, a := range w.Addresses {
				// The Go wallet's address path is what follows the account.
				path := "m" + a.Path[len("m/45'/111111'/0'"):]
				if len(keys) == 1 {
					// The Go wallet makes a one-key wallet at purpose 44.
					skipped++
					continue
				}
				for _, ecdsa := range []bool{false, true} {
					addr, err := libkaspawallet.Address(params, keys, g.Required, path, ecdsa)
					if err != nil {
						panic(err)
					}
					want := a.Address
					if ecdsa {
						want = a.Ecdsa.Address
					}
					if addr.String() != want {
						fmt.Printf("ADDRESS DIFFERS %d of %d at %s ecdsa=%v\n go: %s\n rk: %s\n", g.Required, len(keys), a.Path, ecdsa, addr, want)
						os.Exit(1)
					}
					checked++
				}
			}
		}
	}
	fmt.Printf("%d addresses agree, %d one-key addresses not compared\n", checked, skipped)
}
