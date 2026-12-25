.PHONY: all build capture rehearse break

all: build capture rehearse  ## Build Tansu, capture mainnet and rehearse the upgrade

build:  ## Fetch Tansu at the pinned commit and build its contract
	./scripts/build-tansu.sh

capture:  ## Capture the current mainnet state into mainnet.json, which Git ignores
	./scripts/capture.sh

rehearse:  ## Run the rehearsal on the last capture, without network
	cargo fetch --locked
	cargo test --locked --offline -- --nocapture

break:  ## Add a field to a stored struct, and check that the rehearsal fails
	./scripts/break-it.sh
