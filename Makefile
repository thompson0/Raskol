.PHONY: up down migrate test gen-contracts check-contracts fmt lint run mock dev dev-keys mfa-key

ifneq (,$(wildcard .env))
include .env
export
endif

up:
	docker compose up -d --wait --remove-orphans postgres redis mailpit seaweedfs coturn
	docker compose run --rm seaweedfs-init

down:
	docker compose down

migrate:
	cargo run -p raskol-migration -- up

test:
	cargo nextest run --workspace

gen-contracts:
	cargo run -p xtask -- gen-contracts

check-contracts:
	cargo run -p xtask -- check-contracts

fmt:
	cargo fmt --all -- --check

lint:
	cargo fmt --all -- --check
	cargo clippy --workspace --all-targets -- -D warnings

run:
	cargo run -p raskol-server

dev:
	./scripts/dev.sh

mock:
	cargo run -p raskol-dev-server

dev-keys:
	mkdir -p config
	openssl genpkey -algorithm ed25519 -out config/jwt_private.pem
	openssl pkey -in config/jwt_private.pem -pubout -out config/jwt_public.pem

mfa-key:
	openssl rand -base64 32
