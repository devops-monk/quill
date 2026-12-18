<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { Database, Loader2, RefreshCw } from "@lucide/vue";
import { aiReindexSchema, aiSchemaIndexStatus, type SchemaIndexStatus } from "@/lib/backend/api";
import { buildIndexRows, formatAge, STATE_LABELS, type IndexState } from "@/lib/ask/schemaIndexStatus";

const props = defineProps<{ connectionId: string; database: string; schema?: string }>();

const REFRESH_EVERY_MS = 15_000;

const statuses = ref<SchemaIndexStatus[]>([]);
const loading = ref(false);
const error = ref("");
const busyKey = ref<string | null>(null);
let timer: ReturnType<typeof setInterval> | undefined;

const rows = computed(() => buildIndexRows(statuses.value, props.connectionId ? { database: props.database, schema: props.schema ?? "" } : undefined));

const BADGE: Record<IndexState, string> = {
  ready: "bg-success-bg text-success",
  partial: "bg-info-bg text-info",
  expiring: "bg-warning-bg text-warning",
  missing: "bg-muted text-muted-foreground",
};

async function load(showSpinner = true) {
  if (!props.connectionId) {
    statuses.value = [];
    return;
  }
  if (showSpinner) loading.value = true;
  try {
    statuses.value = await aiSchemaIndexStatus(props.connectionId);
    error.value = "";
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
  } finally {
    loading.value = false;
  }
}

async function reindex(row: { key: string; database: string; schema: string }) {
  if (busyKey.value) return;
  busyKey.value = row.key;
  error.value = "";
  try {
    await aiReindexSchema(props.connectionId, row.database, row.schema);
    await load(false);
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
  } finally {
    busyKey.value = null;
  }
}

watch(
  () => props.connectionId,
  () => load(),
);
onMounted(() => {
  void load();
  timer = setInterval(() => void load(false), REFRESH_EVERY_MS);
});
onUnmounted(() => clearInterval(timer));
</script>

<template>
  <div class="min-h-0 space-y-3 overflow-y-auto px-5 pb-4" data-ask-schema-index>
    <p class="text-xs text-muted-foreground">Ask reads your schema (tables, columns, keys) so it can pick the right tables. It keeps what it learned for 10 minutes. In very large schemas it loads column details only for the tables a question needs.</p>

    <p v-if="error" class="rounded-lg bg-destructive/10 px-3 py-2 text-sm text-destructive" role="alert">{{ error }}</p>

    <div v-if="loading" class="flex items-center justify-center gap-2 py-8 text-sm text-muted-foreground"><Loader2 class="h-4 w-4 animate-spin" />Loading…</div>
    <div v-else-if="!connectionId" class="py-8 text-center text-sm text-muted-foreground">Select a connection to see its schema index.</div>

    <ul v-else class="space-y-1.5">
      <li v-for="row in rows" :key="row.key" class="flex items-center gap-3 rounded-lg border border-border px-3 py-2.5">
        <Database class="h-4 w-4 shrink-0 text-muted-foreground" />
        <div class="min-w-0 flex-1">
          <p class="truncate text-sm font-medium">
            {{ row.database || "(default)" }}<span v-if="row.schema" class="text-muted-foreground"> · {{ row.schema }}</span>
          </p>
          <p class="text-xs text-muted-foreground">
            <template v-if="row.state === 'missing'">Not learned yet. It is read the first time you ask, or index it now.</template>
            <template v-else>{{ row.detailed }} of {{ row.total }} tables with columns · updated {{ formatAge(row.ageSecs ?? 0) }}</template>
          </p>
        </div>
        <span class="shrink-0 rounded-full px-2.5 py-0.5 text-xs font-medium" :class="BADGE[row.state]">{{ STATE_LABELS[row.state] }}</span>
        <button type="button" :disabled="busyKey !== null" class="inline-flex h-8 shrink-0 items-center gap-1.5 rounded-lg bg-muted px-3 text-sm transition-colors hover:bg-accent disabled:opacity-50" @click="reindex(row)">
          <RefreshCw class="h-3.5 w-3.5" :class="{ 'animate-spin': busyKey === row.key }" />{{ row.state === "missing" ? "Index now" : "Reindex" }}
        </button>
      </li>
    </ul>
  </div>
</template>
