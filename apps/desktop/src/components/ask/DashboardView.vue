<script setup lang="ts">
import { computed, nextTick, onMounted, ref, watch } from "vue";
import { ArrowLeft, ArrowRight, LayoutDashboard, Loader2, Pencil, RefreshCw, SquareTerminal, Trash2 } from "@lucide/vue";
import { aiDeleteDashboardTile, aiListDashboardTiles, aiRenameDashboardTile, aiReorderDashboardTiles, executeQuery, type DashboardTile } from "@/lib/backend/api";
import { suggestChart } from "@/lib/ask/autoChart";
import { moveItem } from "@/lib/ask/dashboardOrder";
import type { QueryResult } from "@/types/database";
import AskChart from "./AskChart.vue";

const props = defineProps<{ connectionId: string }>();
const emit = defineEmits<{ (e: "open-in-editor", payload: { sql: string; database: string; schema?: string }): void }>();

const MAX_ROWS = 200;
const PARALLEL_REFRESHES = 3;
const TABLE_PREVIEW_ROWS = 6;

interface TileState {
  result: QueryResult | null;
  error: string;
  loading: boolean;
  refreshedAt: number | null;
}

const tiles = ref<DashboardTile[]>([]);
const states = ref<Record<string, TileState>>({});
const loading = ref(false);
const error = ref("");
const editingId = ref<string | null>(null);
const editingTitle = ref("");
const confirmingId = ref<string | null>(null);
const renameInput = ref<HTMLInputElement[] | HTMLInputElement | null>(null);

const refreshing = computed(() => Object.values(states.value).some((state) => state.loading));

function stateOf(id: string): TileState {
  return (states.value[id] ??= { result: null, error: "", loading: false, refreshedAt: null });
}

async function refreshTile(tile: DashboardTile) {
  const state = stateOf(tile.id);
  state.loading = true;
  state.error = "";
  try {
    state.result = await executeQuery(tile.connectionId, tile.database, tile.sql, tile.schema || undefined, undefined, { maxRows: MAX_ROWS });
    state.refreshedAt = Date.now();
  } catch (e) {
    state.error = e instanceof Error ? e.message : String(e);
  } finally {
    state.loading = false;
  }
}

async function refreshAll() {
  const queue = [...tiles.value];
  const workers = Array.from({ length: Math.min(PARALLEL_REFRESHES, queue.length) }, async () => {
    for (let tile = queue.shift(); tile; tile = queue.shift()) await refreshTile(tile);
  });
  await Promise.all(workers);
}

async function load() {
  tiles.value = [];
  if (!props.connectionId) return;
  loading.value = true;
  error.value = "";
  try {
    tiles.value = await aiListDashboardTiles(props.connectionId);
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
  } finally {
    loading.value = false;
  }
  void refreshAll();
}

async function move(id: string, offset: -1 | 1) {
  const reordered = moveItem(tiles.value, id, offset);
  if (reordered === tiles.value) return;
  tiles.value = reordered;
  try {
    await aiReorderDashboardTiles(
      props.connectionId,
      reordered.map((tile) => tile.id),
    );
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
    await load();
  }
}

async function startRename(tile: DashboardTile) {
  editingId.value = tile.id;
  editingTitle.value = tile.title;
  await nextTick();
  const input = Array.isArray(renameInput.value) ? renameInput.value[0] : renameInput.value;
  input?.focus();
  input?.select();
}

async function commitRename(tile: DashboardTile) {
  if (editingId.value !== tile.id) return;
  const title = editingTitle.value.trim();
  editingId.value = null;
  if (!title || title === tile.title) return;
  try {
    await aiRenameDashboardTile(tile.id, title);
    tile.title = title;
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
  }
}

async function remove(tile: DashboardTile) {
  if (confirmingId.value !== tile.id) {
    confirmingId.value = tile.id;
    return;
  }
  confirmingId.value = null;
  try {
    await aiDeleteDashboardTile(tile.id);
    tiles.value = tiles.value.filter((candidate) => candidate.id !== tile.id);
    delete states.value[tile.id];
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
  }
}

function chartFor(result: QueryResult | null) {
  return result ? suggestChart(result) : null;
}

function singleValue(result: QueryResult | null): string | null {
  if (!result || result.rows.length !== 1 || result.columns.length !== 1) return null;
  const value = result.rows[0][0];
  return value === null ? "NULL" : String(value);
}

function timeLabel(at: number | null): string {
  return at ? new Date(at).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }) : "";
}

watch(() => props.connectionId, load);
onMounted(load);
</script>

<template>
  <div class="min-h-0 space-y-3 overflow-y-auto px-5 pb-4" data-ask-dashboard>
    <div class="flex items-center justify-between">
      <p class="text-xs text-muted-foreground">{{ tiles.length }} {{ tiles.length === 1 ? "tile" : "tiles" }}. Pinned answers re-run their read-only SQL when you open or refresh the dashboard.</p>
      <button type="button" :disabled="refreshing || !tiles.length" class="inline-flex h-8 items-center gap-1.5 rounded-lg bg-muted px-3 text-sm transition-colors hover:bg-accent disabled:opacity-50" @click="refreshAll">
        <RefreshCw class="h-3.5 w-3.5" :class="{ 'animate-spin': refreshing }" />Refresh all
      </button>
    </div>

    <p v-if="error" class="rounded-lg bg-destructive/10 px-3 py-2 text-sm text-destructive" role="alert">{{ error }}</p>

    <div v-if="loading" class="flex items-center justify-center gap-2 py-10 text-sm text-muted-foreground"><Loader2 class="h-4 w-4 animate-spin" />Loading…</div>
    <div v-else-if="!connectionId" class="py-10 text-center text-sm text-muted-foreground">Select a connection to see its dashboard.</div>
    <div v-else-if="!tiles.length" class="flex flex-col items-center gap-2 py-10 text-center text-sm text-muted-foreground">
      <LayoutDashboard class="h-6 w-6 text-primary" />
      <p class="font-medium text-foreground">Nothing pinned yet</p>
      <p class="max-w-sm">Ask a question, run the answer, then choose “Pin to dashboard” to keep it here.</p>
    </div>

    <div v-else class="grid gap-3 md:grid-cols-2">
      <section v-for="(tile, index) in tiles" :key="tile.id" class="flex min-w-0 flex-col rounded-xl border border-border bg-card p-3 shadow-sm">
        <header class="mb-2 flex items-start gap-1">
          <input
            v-if="editingId === tile.id"
            ref="renameInput"
            v-model="editingTitle"
            maxlength="100"
            class="h-7 min-w-0 flex-1 rounded-md border border-primary bg-transparent px-2 text-sm font-medium outline-none"
            aria-label="Tile title"
            @keydown.enter.prevent="commitRename(tile)"
            @keydown.esc.prevent="editingId = null"
            @blur="commitRename(tile)"
          />
          <h3 v-else class="min-w-0 flex-1 truncate text-sm font-medium" :title="tile.question || tile.title">{{ tile.title }}</h3>
          <button type="button" class="rounded-md p-1 text-muted-foreground hover:bg-muted hover:text-foreground" aria-label="Rename tile" @click="startRename(tile)"><Pencil class="h-3.5 w-3.5" /></button>
          <button type="button" class="rounded-md p-1 text-muted-foreground hover:bg-muted hover:text-foreground disabled:opacity-40" aria-label="Refresh tile" :disabled="stateOf(tile.id).loading" @click="refreshTile(tile)">
            <RefreshCw class="h-3.5 w-3.5" :class="{ 'animate-spin': stateOf(tile.id).loading }" />
          </button>
        </header>

        <div class="min-h-[180px] flex-1">
          <p v-if="stateOf(tile.id).error" class="rounded-lg bg-destructive/10 px-3 py-2 text-xs text-destructive" role="alert">{{ stateOf(tile.id).error }}</p>
          <div v-else-if="!stateOf(tile.id).result" class="flex h-[180px] items-center justify-center text-muted-foreground"><Loader2 class="h-4 w-4 animate-spin" /></div>
          <p v-else-if="singleValue(stateOf(tile.id).result)" class="flex h-[180px] items-center justify-center text-4xl font-semibold tracking-tight tabular-nums">{{ singleValue(stateOf(tile.id).result) }}</p>
          <AskChart v-else-if="chartFor(stateOf(tile.id).result)" :spec="chartFor(stateOf(tile.id).result)!" :height="200" />
          <div v-else class="max-h-[200px] overflow-auto rounded-lg border border-border">
            <table class="w-full border-collapse text-xs">
              <thead class="sticky top-0 bg-muted">
                <tr>
                  <th v-for="c in stateOf(tile.id).result!.columns" :key="c" class="whitespace-nowrap px-2 py-1 text-left font-medium">{{ c }}</th>
                </tr>
              </thead>
              <tbody>
                <tr v-for="(row, i) in stateOf(tile.id).result!.rows.slice(0, TABLE_PREVIEW_ROWS)" :key="i" class="odd:bg-muted/30">
                  <td v-for="(value, j) in row" :key="j" class="max-w-40 truncate whitespace-nowrap px-2 py-1 font-mono">{{ value === null ? "NULL" : value }}</td>
                </tr>
              </tbody>
            </table>
          </div>
        </div>

        <footer class="mt-2 flex items-center gap-1 text-xs text-muted-foreground">
          <span class="min-w-0 flex-1 truncate">{{ stateOf(tile.id).refreshedAt ? `Updated ${timeLabel(stateOf(tile.id).refreshedAt)}` : "" }}</span>
          <button type="button" class="rounded-md p-1 hover:bg-muted hover:text-foreground disabled:opacity-30" aria-label="Move earlier" :disabled="index === 0" @click="move(tile.id, -1)"><ArrowLeft class="h-3.5 w-3.5" /></button>
          <button type="button" class="rounded-md p-1 hover:bg-muted hover:text-foreground disabled:opacity-30" aria-label="Move later" :disabled="index === tiles.length - 1" @click="move(tile.id, 1)"><ArrowRight class="h-3.5 w-3.5" /></button>
          <button type="button" class="rounded-md p-1 hover:bg-muted hover:text-foreground" aria-label="Open in editor" @click="emit('open-in-editor', { sql: tile.sql, database: tile.database, schema: tile.schema || undefined })"><SquareTerminal class="h-3.5 w-3.5" /></button>
          <button
            type="button"
            class="inline-flex items-center gap-1 rounded-md p-1 transition-colors"
            :class="confirmingId === tile.id ? 'bg-destructive px-2 text-white' : 'text-destructive hover:bg-destructive/10'"
            :aria-label="confirmingId === tile.id ? 'Confirm delete' : 'Delete tile'"
            @click="remove(tile)"
          >
            <Trash2 class="h-3.5 w-3.5" /><span v-if="confirmingId === tile.id">Confirm</span>
          </button>
        </footer>
      </section>
    </div>
  </div>
</template>
