# Audit Mowgli — synthèse (2026-12-01)

Audit complet du dépôt au commit `8aaf7ac` : sécurité, fonctionnalités, TODO, architecture, doc.
Rapports détaillés (en anglais, avec `fichier:ligne`) :

| Rapport | Contenu |
|---|---|
| [security-server.md](security-server.md) | nixontabd + déploiement : 27 constats (3 hauts, 10 moyens, 9 bas, 5 info), inventaire des 25 routes |
| [security-client-guest.md](security-client-guest.md) | page, worker, VM invitée, LLM : 19 constats (3 hauts, 5 moyens), frontières de confiance |
| [functional.md](functional.md) | doc vs code, résultats des tests, contrat UI↔serveur |
| [todos.md](todos.md) | ~95 items par thème, P0–P3, effort, feuille de route en 3 jalons |
| [../architecture.md](../architecture.md) | 11 schémas Mermaid + carte du code |
| [../getting-started.md](../getting-started.md) | démarrage, boucle de dev, tests, déploiement, glossaire |

Méthode : lecture de code par six agents, puis vérification manuelle des constats « High » et
du bug de session ci-dessous. Rien n'a été testé contre le site déployé. Tests navigateur non
lancés (pas de Chromium sur la machine d'audit).

## Verdict

Le PoC est **fonctionnellement solide** : ce que la doc déclare « works » fonctionne, tous les
tests exécutables passent (cargo test 14/14, tsc, boot 8/8, catalog, secrets, port-proxy,
modules-api), le contrat UI↔serveur est cohérent. Aucune traversée de chemin, Argon2id, jetons
hachés, secrets chiffrés au repos, pas de sink XSS, clés LLM et SSH hors de la VM.

Il **n'est pas prêt à être confié** à des utilisateurs non techniques : la frontière
« VM / LLM non fiable » ne tient pas (secrets, agent SSH, confirmations), et le serveur offre un
relais TCP ouvert protégé uniquement par le mot de passe Caddy partagé.

## Constats prioritaires (vérifiés dans le code)

| # | Gravité | Constat | Où |
|---|---|---|---|
| S-F01 | Haute | `/wisp/` : relais TCP sans authentification | `server/src/main.rs:163` |
| S-F02 | Haute | Aucun contrôle `Origin` sur les WebSockets (détournement cross-site avec le basic-auth en cache) | `server/src/main.rs` |
| S-F03 | Haute | Politique d'egress : IP publiques du serveur et préfixes IPv6 de transition (`64:ff9b::/96`, `2002::/16`, Teredo) non bloqués | `server/src/policy.rs:17` |
| C-H2 | Haute | « Demander avant d'envoyer » n'existe que dans le prompt ; `vm_exec` = bash sans garde, sudo sans mot de passe → injection de prompt via un mail = exfiltration | `agent/src/lib.rs`, `ui/src/personas.ts:142` |
| C-H1 | Haute | Secrets « par programme » seulement en apparence : tout processus invité obtient `git/*` (token GitHub scope `repo`), `mail/*`, `ftp/*` | `nix/secrets.nix:103-113`, `ui/src/vm.ts:472` |
| C-H3 | Haute | L'agent SSH de la page signe tout, pour tout uid, sans confirmation | `ui/src/sshagent.ts:65-73` |
| BUG | Moyenne | Un 2ᵉ onglet (copie jetable) appelle `dropSession()` et **efface la session sauvegardée du 1er** | `ui/src/vm.ts:305` |
| S-F04 | Moyenne | Serveurs web invités en `p<port>-<token>.baloo.wagu.lu` : même site que `compta.wagu.lu` (cookies, SameSite) | `server/src/proxy.rs` |
| S-F13 | Moyenne | nixontabd tourne sous `debian` (sudo NOPASSWD), à côté de Dolibarr, sans durcissement systemd | déploiement |
| C-M1 | Moyenne | Pas de CSP ; `window.nixontab` expose vault/vm ; jetons en localStorage | `ui/index.html`, `ui/src/main.ts:136` |
| C-M5 | Moyenne | Une compromission root survit à « Fresh boot » et aux mises à jour d'image (overlay du store persistant) | `nix/guest.nix:104`, `nix/persist.nix:82` |

Ressources (S-F05…F08) : files WISP non bornées, grants LLM jamais purgés, Argon2 sur le runtime
async, pas de quotas ni de rate-limit login, création illimitée d'anonymes.

## Plan d'action proposé

**Lot 1 — fermer le serveur (≈ 2-3 jours)**
1. WISP : exiger le jeton utilisateur (ou un grant à usage unique) + contrôle `Origin` sur tous les WS.
2. Egress : refuser les IP du serveur (auto-détection + `--deny`), `64:ff9b::/96`, `2002::/16`, `2001::/32`.
3. Limites : bornes des canaux WISP, purge des grants, `spawn_blocking` pour Argon2/IO, rate-limit login, quotas anonymes.
4. Déploiement : utilisateur système dédié, `ProtectSystem=strict`, `NoNewPrivileges`, etc. ; domaine distinct (pas `*.wagu.lu`) pour les ports invités.

**Lot 2 — frontière VM/LLM (≈ 1 semaine)**
5. Outils sensibles (envoyer un mail, `git push`, publier, payer) exécutés par la page avec confirmation UI, pas par bash dans la VM.
6. Plus de `git/*` par défaut dans l'invité ; token GitHub à portée réduite (fine-grained) ; consentement à la première délivrance d'un secret.
7. Agent SSH : confirmation par hôte/usage.
8. Sudo avec mot de passe (ou désactivé) pour `user` ; vérifier l'intégrité du store au boot.

**Lot 3 — page (≈ 2-3 jours)**
9. Corriger le bug `dropSession()` du 2ᵉ onglet (ne rien supprimer si `!canKeep`).
10. CSP stricte, `Referrer-Policy`, `X-Content-Type-Options` ; pas de `window.nixontab` en production.
11. Snapshots authentifiés (signature/MAC avec une clé non publique).

Ensuite : la feuille de route de [todos.md](todos.md) (renommage Mowgli + migration, CI, sauvegarde
de la clé serveur, Baloo sur IronClaw, Courrier brouillons/réponses, Sites, Compta/Dolibarr).

## Suivi des correctifs serveur (branche `audit/server-hardening`)

Côté VM et assistant (C-H1…C-L*) : volontairement non traité dans ce lot.

| # | État | Correctif |
|---|---|---|
| F-01 | ✅ corrigé | `/wisp/` exige un grant (obtenu avec le jeton utilisateur) ; 4 connexions par utilisateur |
| F-02 | ✅ corrigé | `Origin` vérifié sur tous les WebSockets (`/wisp/`, proxy control/conn) |
| F-03 | ✅ corrigé | IP sortantes de l'hôte détectées au démarrage + `--wisp-deny` ; NAT64, 6to4, Teredo, `::/96`, TEST-NETs |
| F-04 | 🟡 partiel | `Domain=` retiré des `Set-Cookie` invités ; reste à servir le site sur un domaine dédié (déploiement) |
| F-05 | ✅ corrigé | files WISP bornées, stream fermé si le client ignore le contrôle de flux |
| F-06 | ✅ corrigé | grants purgés à l'insertion, 8 par utilisateur, clés ≤ 1 KiB |
| F-07 | ✅ corrigé | Argon2 en `spawn_blocking`, 2 simultanés ; login limité (10 / 10 min par IP et par nom) |
| F-08 | ✅ corrigé | 30 nouveaux anonymes / h / IP ; 256 secrets de 1 MiB max par utilisateur |
| F-09 | ✅ corrigé | connexions expirant après 60 j (anonyme exclu), 32 max, changement de mot de passe (déconnecte les autres navigateurs), Réglages › Moi |
| F-10 | ✅ corrigé | `/llm-relay/` ne transmet plus l'`Authorization: Basic` ni `X-Forwarded-*` |
| F-11 | ✅ corrigé | réponses du relais en `CSP: sandbox` + `nosniff` |
| F-12 | ✅ corrigé | proxy invité : `Authorization: Basic` et `Proxy-Authorization` retirés |
| F-13 | 🟡 prêt | unité durcie `deploy/nixontab.service` (utilisateur dédié) ; **pas encore déployée** sur le VPS |
| F-14 | ✅ corrigé | verrou sur les mises à jour de `user.json`, fichiers temporaires uniques |
| F-15 | 🟡 partiel | limitation du login ; l'énumération via « nom déjà pris » à l'inscription reste |
| F-16 | ✅ corrigé | grant transmis en cookie HttpOnly/Strict sur `/wisp/`, plus dans l'URL |
| F-17 | ✅ corrigé | proxy supprimé si sa ligne de contrôle ne se connecte pas en 60 s |
| F-18 | ✅ corrigé | caractères de contrôle neutralisés dans `access.log` |
| F-19 | ✅ corrigé | le relais logue l'hôte et le chemin, pas la query |
| F-20 | ✅ corrigé | timeouts de connexion (10 s) et de lecture (300 s) ; flux WISP fermé après 30 min d'inactivité |
| F-21 | ✅ corrigé | un jeton d'impersonation ne peut ni s'inscrire ni exporter/importer/tourner la clé |
| F-22 | ⏳ ouvert | scope GitHub `repo` (lié au côté VM : à traiter avec C-H1) |
| F-25 | ✅ corrigé | CSP du site (`--csp`), `nosniff`, `Referrer-Policy` |
| F-23, F-24, F-26, F-27 | ⏳ ouvert / info | inchangés |

Tests : `cargo test` 22/22, `tests/port-proxy.mjs`, `tests/modules-api.mjs`, nouveau
`tests/server-hardening.mjs` — tous OK.

## Ce que l'audit n'a pas couvert

- Tests Chromium (9), `ui-courrier`, `agent-live`/`agent-node` (clé réelle), `session.mjs` (`image-next`), `nix build .#site` complet.
- `cargo audit` (dépendances vs advisories).
- Configuration réelle de Caddy / du VPS (déduite des notes de déploiement).
- Rendu des diagrammes Mermaid (validés à la lecture seulement).
