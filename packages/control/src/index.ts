import { amendConfig, type ResolvedConfig } from "@canopy/config"
import { createPolicySet, hashCollection, type PolicySet } from "@canopy/policy"
import { directoryPolicies } from "@canopy/realtime"
import {
  AuditLog,
  type Canopy,
  type CreateCanopyOptions,
  createCanopy,
  hashContexts,
  PolicyStore,
  planServerRole,
} from "@canopy/server"

/** Options for starting the control plane. */
export interface CreateControlPlaneOptions extends Pick<
  CreateCanopyOptions,
  "logger" | "mongo" | "onSetupToken"
> {
  /** Policy folder to publish at startup. Defaults to the configured folder. Pass false to skip publishing. */
  readonly policyDir?: string | false
}

async function publishPolicies(store: PolicyStore, local: PolicySet): Promise<void> {
  const actor = { type: "system", id: "canopy-control" } as const
  const { definitions, stored } = await store.all()
  const contexts = await store.getContexts()
  const finalDefinitions = new Map([...definitions, ...local.collections])
  createPolicySet([...finalDefinitions.values()], local.contexts)
  const stagedLookups = { ...local.contexts, ...contexts?.lookups }
  let contextVersion = contexts?.version ?? 0
  let contextHash = contexts?.hash ?? hashContexts({})
  const publishLookups = async (lookups: PolicySet["contexts"]) => {
    if (hashContexts(lookups) === contextHash) return
    const result = await store.publishContexts({ lookups, expectedVersion: contextVersion, actor })
    contextVersion = result.stored.version
    contextHash = result.stored.hash
  }
  await publishLookups(stagedLookups)
  for (const definition of local.collections.values()) {
    const current = stored.get(definition.collection)
    if (current?.hash === hashCollection(definition)) continue
    await store.publish({ definition, expectedVersion: current?.version ?? 0, actor })
  }
  await publishLookups(local.contexts)
}

/**
 * Starts the control plane with auth, the admin API and webhooks. Migrates the meta database and
 * publishes changed definitions from the policy folder before loading policies from MongoDB.
 */
export async function createControlPlane(
  config: ResolvedConfig,
  options: CreateControlPlaneOptions = {},
): Promise<Canopy> {
  const { policyDir = "dir" in config.policies ? config.policies.dir : false, ...server } = options
  const authOnly = process.env["CANOPY_SPLIT_AUTH_ONLY"] === "on"
  const local =
    authOnly || policyDir === false ? undefined : await directoryPolicies(policyDir).load()
  const plan = planServerRole(config, "control")
  const metaDatabase = config.mongodb.metaDatabase
  return createCanopy(
    amendConfig(plan.config, {
      policies: { source: "database", watch: config.policies.watch },
      ...(authOnly
        ? {
            server: { ...plan.config.server, adminListen: undefined },
            webhooks: { ...config.webhooks, triggers: {}, schedules: {} },
          }
        : {}),
    }),
    {
      ...server,
      ...plan.options,
      migrate: !authOnly,
      ...(authOnly
        ? {
            onSetupToken: false,
            serves: (path: string) =>
              path === "/healthz" ||
              path === "/readyz" ||
              path === "/.well-known/jwks.json" ||
              path === "/auth/v1" ||
              path.startsWith("/auth/v1/") ||
              path === "/admin/v1/users" ||
              path.startsWith("/admin/v1/users/"),
          }
        : {}),
      ...(local === undefined
        ? {}
        : {
            afterMigrate: (client) =>
              publishPolicies(
                new PolicyStore({
                  client,
                  metaDatabase,
                  audit: new AuditLog(client.db(metaDatabase)),
                  writable: true,
                }),
                local,
              ),
          }),
    },
  )
}
