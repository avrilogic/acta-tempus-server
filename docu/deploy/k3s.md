# Deploy on k3s

Runs ActaTempus on [k3s](https://k3s.io) with the Helm chart in
[`deploy/helm/acta-tempus`](../../deploy/helm/acta-tempus): two app pods with
rolling updates, and by default one PostgreSQL pod; one machine is enough. Allow
about 30 minutes. For a single container without Kubernetes, see
[Docker](docker.md). Design and decisions:
[feat/multi-node](../feat/multi-node/02_plan.md).

```
                    browser
                       │ :443
              ┌────────▼────────┐
              │ Traefik ingress │  certificate: cert-manager or your own
              └───┬─────────┬───┘
            ┌─────▼──┐   ┌──▼─────┐
            │ app #1 │   │ app #2 │   init container: migrations
            └─┬────┬─┘   └─┬────┬─┘
              │    └───────┼──┐ │
          ┌───▼────────────▼┐ ▼ ▼
          │   PostgreSQL    │ uploads: volume or S3
          └─────────────────┘
```

| Component  | Default        | Notes                                                                   |
| ---------- | -------------- | ----------------------------------------------------------------------- |
| App        | 2 pods         | rolling updates without downtime, PodDisruptionBudget `minAvailable: 1` |
| Migrations | init container | every app pod runs `migrate` first; an advisory lock serialises them    |
| PostgreSQL | 1 pod + volume | `postgresql.enabled`; no replication, so back it up                     |
| Uploads    | volume         | `storage.driver: fs` (default) or `s3`                                  |
| Ingress    | Traefik        | ships with k3s; streams the live events without extra settings          |

## Requirements

- A Linux **VM or server**, not an LXC container (the kubelet needs `/dev/kmsg`
  and kernel settings an unprivileged container does not have; for tests inside
  LXC see [k3d](#try-it-locally-with-k3d)).
- 2 vCPU and 2 GB RAM. The chart requests 50m CPU and 32 MiB per app pod plus 50m
  and 128 MiB for PostgreSQL; most of the memory is for k3s itself.
- A DNS name pointing at the machine; for Let's Encrypt also ports 80 and 443
  reachable from the internet.
- Outbound internet for the images (`ghcr.io`, for PostgreSQL Docker Hub), or a mirror.
- A checkout of this repository on the machine you run `helm` from (the chart is
  not published to a chart repository).

## 1. Install k3s and Helm

```sh
curl -sfL https://get.k3s.io | sh -
sudo k3s kubectl get nodes                    # STATUS Ready

mkdir -p ~/.kube
sudo cp /etc/rancher/k3s/k3s.yaml ~/.kube/config && sudo chown "$USER" ~/.kube/config
chmod 600 ~/.kube/config

curl -fsSL https://raw.githubusercontent.com/helm/helm/main/scripts/get-helm-3 | bash
kubectl get nodes && helm version
```

Traefik (ingress) and the `local-path` storage class come with k3s.

## 2. Choose the image

Nothing to do for a release: the chart takes `ghcr.io/avrilogic/acta-tempus`, which needs
no account, and without `image.tag` its `appVersion`, the last release. The image is there
from 0.5.0 on, for `linux/amd64`.

The rest of this step is for an image of your own. This chart starts `0.4.0` and later; the
images before are the ones with Node (the pod stays in `Init`).

Build the image and load it straight into k3s:

```sh
docker build --build-arg APP_VERSION=$(git rev-parse --short HEAD) -t acta-tempus:$(git rev-parse --short HEAD) .
docker save acta-tempus:$(git rev-parse --short HEAD) | sudo k3s ctr images import -
```

Then use `image.repository: acta-tempus`, `image.tag: <commit>` and
`image.pullPolicy: Never` in step 4. On several nodes import it on each, or push it to a
registry ([tags](../docker.md#published-image)) and set
`image.repository: registry.example.com/you/acta-tempus`.

**Private registry:** create a pull secret with a token that has `read:package`,
and list it under `imagePullSecrets` in step 4.

```sh
kubectl create namespace acta-tempus
kubectl -n acta-tempus create secret docker-registry registry \
  --docker-server=registry.example.com --docker-username=<user> --docker-password=<token>
```

**Registry with its own CA**: containerd must trust the
CA. On **every** node create `/etc/rancher/k3s/registries.yaml`

```yaml
configs:
  registry.example.com:
    tls:
      ca_file: /etc/ssl/certs/my-root-ca.pem # path to your root CA
```

and run `sudo systemctl restart k3s` (`k3s-agent` on agent nodes).

## 3. HTTPS

Pick one.

**A — Let's Encrypt with cert-manager** (public DNS name, port 80 open):

```sh
helm repo add jetstack https://charts.jetstack.io
helm install cert-manager jetstack/cert-manager -n cert-manager --create-namespace \
  --set crds.enabled=true --wait

kubectl apply -f - <<'YAML'
apiVersion: cert-manager.io/v1
kind: ClusterIssuer
metadata:
  name: letsencrypt
spec:
  acme:
    server: https://acme-v02.api.letsencrypt.org/directory
    email: admin@example.com
    privateKeySecretRef:
      name: letsencrypt-account
    solvers:
      - http01:
          ingress:
            ingressClassName: traefik
YAML
```

**B — your own certificate** (internal name, home CA):

```sh
kubectl create namespace acta-tempus   # if not done in step 2
kubectl -n acta-tempus create secret tls acta-tempus-tls --cert=zeit.crt --key=zeit.key
```

**C — plain HTTP** in a trusted network: skip this step; use an `http://` origin
and no `tls` block below.

## 4. Write the values file

Keep it next to your other infrastructure config (it holds no secrets):

```yaml
# values.prod.yaml
image:
  tag: "1.0.0"
# imagePullSecrets: [{ name: registry }]   # private registry (step 2)

# Exactly the URL users open. Calls from pages of any other origin are refused.
origin: https://zeit.example.com

ingress:
  host: zeit.example.com
  annotations:
    cert-manager.io/cluster-issuer: letsencrypt # option A only
  tls:
    - secretName: acta-tempus-tls # A: created by cert-manager, B: your secret
      hosts: [zeit.example.com]
```

Cookies are marked `Secure` automatically for an `https://` origin. All other
settings are documented in
[`values.yaml`](../../deploy/helm/acta-tempus/values.yaml); the common ones are
under [Variants](#variants).

## 5. Install

```sh
helm install acta-tempus deploy/helm/acta-tempus \
  -n acta-tempus --create-namespace -f values.prod.yaml --wait
```

`--wait` returns once both app pods are ready. Check:

```sh
kubectl -n acta-tempus get pods,ingress,certificate
kubectl -n acta-tempus logs deploy/acta-tempus     # "listening address=0.0.0.0:3000"
curl https://zeit.example.com/readyz
# {"status":"ready","db":"up"}
```

Right after `--wait` returns, Traefik may answer `no available server` for a few
seconds until it picks up the new pods.

## 6. Create the first accounts

A new installation has no accounts. Register at
`https://zeit.example.com/register`; that is a personal workspace. For a team,
register an admin account, promote it to platform admin and create the team in the
UI:

```sh
kubectl -n acta-tempus exec acta-tempus-postgresql-0 -- psql -U acta -d acta_tempus -c \
  "UPDATE users SET is_superadmin = true WHERE email = 'admin@example.com'"
```

Reload the page and go on as in the
[Docker guide](docker.md#5-create-the-first-accounts), step 3.

## Operating

### Update

```sh
helm upgrade acta-tempus deploy/helm/acta-tempus -n acta-tempus \
  -f values.prod.yaml --set image.tag=1.2.4 --wait
```

Or change `image.tag` in the values file; then the file stays the full record of
what runs. New pods migrate the schema before they start, and the old ones serve
until the new ones are ready (`maxUnavailable: 0`). A failing migration leaves the
new pod in `Init` and the old pods serving. Take a [backup](#back-up) first.

### Update from 0.3

The app is now one program without Node, and Valkey is gone; the database is taken
over by the first `migrate`.

1. Take a backup. With uploads on the volume, use the commands of the guide of 0.3
   or the helper pod [below](#back-up).
2. Remove `valkey` and `redis` from your values file. An internal CA for outgoing
   https no longer goes in through `NODE_EXTRA_CA_CERTS`.
3. Upgrade with the chart of the new version and the new `image.tag`. Helm removes
   the Valkey pod.

Pods of 0.3 and new ones serve side by side for a moment. Whoever reaches an old
one then sees the sign-in page; reloading a little later is enough. Pages that are
still open from 0.3 load anew with their next navigation.

### Roll back

```sh
helm history acta-tempus -n acta-tempus
helm rollback acta-tempus -n acta-tempus      # previous image and values
```

`helm rollback` does **not** roll back the schema; migrations are written so that
the previous release works with it. After going back to 0.3 everybody signs in once
more.

### Scale

```sh
helm upgrade … --set replicaCount=3
# or let k3s's metrics-server drive it:
helm upgrade … --set autoscaling.enabled=true --set autoscaling.maxReplicas=4
```

Each pod opens up to `config.databasePoolMax` (10) connections, and one pod keeps
one more for postgate's feed; keep the sum below PostgreSQL's `max_connections`
(100).

### Back up

The database:

```sh
kubectl -n acta-tempus exec acta-tempus-postgresql-0 -- \
  pg_dump -U acta -Fc acta_tempus > acta-tempus-$(date +%F).dump
```

The uploads, with `storage.driver: fs` (with `s3`, back up the bucket instead).
The app's image has no shell and no `tar`, so a small pod opens the volume:

```sh
kubectl -n acta-tempus apply -f - <<'YAML'
apiVersion: v1
kind: Pod
metadata:
  name: uploads
spec:
  restartPolicy: Never
  securityContext: { runAsUser: 1000, runAsGroup: 1000, fsGroup: 1000 }
  containers:
    - name: shell
      image: busybox
      command: [sleep, '3600']
      volumeMounts: [{ name: uploads, mountPath: /data }]
  volumes:
    - name: uploads
      persistentVolumeClaim: { claimName: acta-tempus-uploads }
YAML
kubectl -n acta-tempus wait --for=condition=Ready pod/uploads
kubectl -n acta-tempus exec uploads -- tar czf - -C /data . > uploads-$(date +%F).tgz
kubectl -n acta-tempus delete pod uploads
```

### Restore

```sh
kubectl -n acta-tempus scale deploy/acta-tempus --replicas=0
kubectl -n acta-tempus exec -i acta-tempus-postgresql-0 -- \
  pg_restore -U acta -d acta_tempus --clean --if-exists --no-owner < acta-tempus-2026-10-04.dump
# the uploads, with the pod "uploads" from above
kubectl -n acta-tempus exec -i uploads -- tar xzf - -C /data < uploads-2026-10-04.tgz
kubectl -n acta-tempus delete pod uploads
kubectl -n acta-tempus scale deploy/acta-tempus --replicas=2
kubectl -n acta-tempus rollout status deploy/acta-tempus
```

The next `helm upgrade` resets the replica count from the values.

### Uninstall

```sh
helm uninstall acta-tempus -n acta-tempus
```

Kept on purpose: the PostgreSQL volume, the uploads volume and the Secret with the
generated database password; a later `helm install` with the same name picks all
three up again. To remove everything: `kubectl delete namespace acta-tempus`.

## Variants

```yaml
# External PostgreSQL instead of the bundled pod
postgresql:
  enabled: false
database:
  existingSecret: acta-tempus-db # key DATABASE_URL

# Uploads in S3 (RustFS, Garage, MinIO, AWS …); the bucket must exist
storage:
  driver: s3
  s3:
    endpoint: http://rustfs.infra:9000
    bucket: acta-tempus
    existingSecret: acta-tempus-s3 # keys S3_ACCESS_KEY_ID, S3_SECRET_ACCESS_KEY

# Uploads on a shared volume across several nodes
storage:
  driver: fs
  fs:
    accessMode: ReadWriteMany
    storageClass: longhorn # any RWX class
```

Create the secrets named above with
`kubectl -n acta-tempus create secret generic <name> --from-literal=KEY=value`.
What the settings mean: [docker.md](../docker.md#configuration).

**AI agents (MCP service):** `/mcp` answers on `ingress.host` (or
`config.mcpHosts`, comma-separated) once a platform admin switches on "MCP-Dienst
für Agenten" under Plattform → Einstellungen. Behind Traefik set
`config.addressHeader: x-forwarded-for` (with `config.xffDepth: 1`), so that wrong
API keys are limited per client address. Limits: `config.mcpRequestsPerMinute`,
`config.mcpWritesPerDay`, `config.mcpReportsPerDay`. More:
[agent-bridge.md](../agent-bridge.md).

**Reports to postgate:** `agentReports.postgate.url` and
`agentReports.postgate.key` (or `agentReports.postgate.existingSecret` with the
key `POSTGATE_KEY`). The chart has no setting for an internal CA: a postgate
behind one is best reached over http inside the cluster.

**Mail:** `mail.host`, `mail.user` and `mail.password` (or `mail.existingSecret` with the
key `SMTP_PASSWORD`). Sign-ups are then confirmed with a code, people replace a forgotten
password themselves, and news comes by mail to whoever wants it
([docker.md](../docker.md#mail-and-seats)).

**Signing in with a provider:** `signIn.issuer`, `signIn.clientId` and
`signIn.clientSecret` (or `signIn.existingSecret` with the key `OIDC_CLIENT_SECRET`). With
`config.secretKey` organisations can set up one of their own
([providers.md](../providers.md)).

**Switching from `fs` to `s3`** does not move existing files: copy the contents of
`/data/uploads` into the bucket first, keeping the paths (`documents/…`,
`screenshots/…`, `logos/…`, `reports/…`).

### More nodes

Join further machines as agents:

```sh
sudo cat /var/lib/rancher/k3s/server/node-token          # on the server
curl -sfL https://get.k3s.io | K3S_URL=https://<server>:6443 K3S_TOKEN=<token> sh -
```

Then:

- **Uploads:** the default `ReadWriteOnce` volume (`local-path`) lives on one node
  and pins every app pod there. Use `storage.driver: s3` or a `ReadWriteMany`
  class to spread them.
- **PostgreSQL** stays on the node that holds its volume; it is a single point of
  failure either way. For real redundancy run PostgreSQL outside the chart
  (managed, or an operator such as CloudNativePG) and set
  `postgresql.enabled: false`.
- The app pods spread across nodes on their own (topology spread constraint).

Not tried on a real multi-node cluster yet.

## Troubleshooting

| Symptom                                            | Cause and fix                                                                                                                                                                             |
| -------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Pod `ImagePullBackOff`                             | Wrong `image.tag`, missing `imagePullSecrets`, or the registry's CA is not in `registries.yaml`. `kubectl -n acta-tempus describe pod <pod>`.                                             |
| Pod stuck in `Init`, or `Init:CrashLoopBackOff`    | Migration failing or database unreachable: `kubectl -n acta-tempus logs <pod> -c migrate`.                                                                                                |
| `Invalid configuration:` in the log of `migrate`   | Exactly those settings are wrong; both containers read the same ones.                                                                                                                     |
| `404 page not found` from Traefik                  | `ingress.host` does not match the name in the browser.                                                                                                                                    |
| `no available server` from Traefik                 | No app pod is ready, see the rows above; right after an install it clears within seconds.                                                                                                 |
| Signing in fails with 403                          | `origin` differs from the browser's address (scheme, host, port).                                                                                                                         |
| Certificate stays not ready                        | `kubectl -n acta-tempus describe certificate acta-tempus-tls`; for Let's Encrypt the name must resolve publicly and port 80 must reach Traefik.                                           |
| App pods `Pending` on a multi-node cluster         | The `ReadWriteOnce` uploads volume binds every app pod to its node, and that node is full; see [More nodes](#more-nodes).                                                                 |
| `password authentication failed` after a reinstall | The PostgreSQL volume was initialised with a different password than the Secret holds (the Secret was deleted by hand). Restore the Secret, or set `postgresql.password` to the original. |

## Try it locally with k3d

[k3d](https://k3d.io) runs k3s inside Docker, handy for testing the chart:

```sh
k3d cluster create acta -p "8088:80@loadbalancer" --wait
docker build -t acta-tempus:local .
k3d image import acta-tempus:local -c acta
helm install acta deploy/helm/acta-tempus \
  --set image.repository=acta-tempus --set image.tag=local --set image.pullPolicy=Never \
  --set origin=http://localhost:8088 --set ingress.host="" --set config.demoSeed=true --wait
(cd webui && E2E_BASE_URL=http://localhost:8088 npm run test:e2e)
k3d cluster delete acta
```

**Inside an LXC container** (Proxmox) the kubelet fails with
`open /dev/kmsg: no such file or directory`, and kube-proxy may not set conntrack
sysctls. These two flags confine the workaround to the k3d container:

```sh
k3d cluster create acta -p "8088:80@loadbalancer" --wait \
  --volume "/dev/null:/dev/kmsg@server:0" \
  --k3s-arg "--kube-proxy-arg=conntrack-max-per-core=0@server:0"
```

The guide was gone through step by step on 2026-10-04 with k3d and release 0.1
(install, team, backup and restore, upgrade under load, reinstall on the kept
volumes, switch to S3); not yet again with the version without Node.
