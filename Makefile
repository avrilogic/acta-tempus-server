# ActaTempus — local shortcuts
# Usage: make / make help / make run

.DEFAULT_GOAL := help

NODE_MODULES := webui/node_modules/.package-lock.json
ENV_FILE     := .env
PORT_API     ?= 3000
PORT_DEV     ?= 5173
PORT_CLUSTER ?= 3100

.PHONY: help run dev backend webui install setup deps deps-down db check lint format test gen build \
	up down docker logs restart cluster cluster-down clean e2e audit outdated

help: ## show targets
	@echo "ActaTempus"
	@echo ""
	@grep -E '^[a-zA-Z_-]+:.*?## ' $(MAKEFILE_LIST) | \
		awk 'BEGIN {FS = ":.*?## "}; {printf "  \033[36m%-12s\033[0m %s\n", $$1, $$2}'
	@echo ""
	@echo "Dev:     http://localhost:$(PORT_DEV) (API on :$(PORT_API))"
	@echo "Docker:  http://localhost:$(PORT_API)"
	@echo "Cluster: http://localhost:$(PORT_CLUSTER)"

## —— Local ————————————————————————————————————————————————————————————————————

install: ## npm ci in webui/
	cd webui && npm ci

$(ENV_FILE):
	@cp .env.example $(ENV_FILE)
	@echo "→ $(ENV_FILE) created from .env.example"

$(NODE_MODULES): webui/package-lock.json webui/package.json
	@$(MAKE) --no-print-directory install

deps: ## start PostgreSQL in Docker
	docker compose up -d --wait postgres

deps-down: ## stop PostgreSQL (data stays in the volume)
	docker compose stop postgres

setup: $(ENV_FILE) $(NODE_MODULES) deps db ## dependencies + .env + migrations
	@echo "→ setup done. Start with: make run"

db: ## apply migrations
	set -a; . ./$(ENV_FILE); set +a; cd backend && cargo run -- migrate

run: setup ## backend and web app with hot reload
	@$(MAKE) --no-print-directory -j2 backend webui

dev: run ## alias for run

backend: ## only the backend
	set -a; . ./$(ENV_FILE); set +a; cd backend && PORT=$(PORT_API) cargo run

webui: ## only the web app, its calls go to the backend
	cd webui && ACTA_BACKEND=http://localhost:$(PORT_API) npm run dev -- --port $(PORT_DEV)

## —— Docker ————————————————————————————————————————————————————————————————

up: docker ## alias for docker

docker: ## build the image + start the container (port 3000)
	docker compose up -d --build
	@echo "→ http://localhost:3000"

down: ## stop the Docker containers
	docker compose down

logs: ## follow the Docker logs
	docker compose logs -f

restart: ## restart Docker
	docker compose down
	docker compose up -d --build

cluster: ## 2 app containers behind a round-robin proxy (port 3100)
	docker compose --profile cluster up -d --build --wait postgres s3 app-1 app-2 lb
	@echo "→ http://localhost:$(PORT_CLUSTER)"

cluster-down: ## stop the cluster containers
	docker compose --profile cluster stop app-1 app-2 lb s3

## —— Quality / build ——————————————————————————————————————————————————————

check: ## types and lints: web app and backend
	cd webui && npm run check
	cd backend && cargo clippy --workspace --all-targets -- -D warnings

lint: ## formatting: web app and backend
	cd webui && npm run lint
	cd backend && cargo fmt --all --check

format: ## format everything
	cd webui && npm run format
	cd backend && cargo fmt --all

test: ## tests of the rules and the crates (PostgreSQL from `make deps`)
	cd webui && npm test
	cd backend && cargo test --workspace

e2e: build ## Playwright against the built program
	cd webui && npm run test:e2e

gen: ## code generated from proto/ (check it in)
	cd webui && npm run gen

build: ## the program with the web app inside
	cd webui && npm run build:embed
	cd backend && cargo build

audit: ## known vulnerabilities in dependencies
	node scripts/deps.mjs audit

outdated: ## dependencies that are not the newest
	node scripts/deps.mjs outdated

clean: ## remove build artefacts + node_modules
	rm -rf webui/build webui/.svelte-kit webui/node_modules backend/target
	@echo "→ clean. Then: make setup && make run"
