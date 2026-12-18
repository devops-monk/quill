<script setup lang="ts">
import { computed, nextTick, ref, watch } from "vue";
import { Sparkles, CornerDownLeft, Play, Copy, SquareTerminal, Loader2, RotateCcw, BadgeCheck, LayoutDashboard, Pin, Database } from "@lucide/vue";
import AskChart from "./AskChart.vue";
import SchemaIndexView from "./SchemaIndexView.vue";
import DashboardView from "./DashboardView.vue";
import VerifiedQueriesList from "./VerifiedQueriesList.vue";
import { Dialog, DialogContent, DialogTitle } from "@/components/ui/dialog";
import { aiAsk, aiPinDashboardTile, aiSaveVerifiedQuery, executeQuery, type AiAskAnswer } from "@/lib/backend/api";
import { useSettingsStore, normalizeAiConfig, getAiProviderPreset } from "@/stores/settingsStore";
import { isAiConfigModelCandidate } from "@/lib/ai/aiConfigCandidates";
import { runtimeEffortFromPreference } from "@/lib/ai/aiEffortPreference";
import { isTauriRuntime } from "@/lib/backend/tauriRuntime";
import { suggestChart } from "@/lib/ask/autoChart";
import { uuid } from "@/lib/common/utils";
import type { QueryResult } from "@/types/database";

const props = defineProps<{
  open: boolean;
  /** Where the question runs. Empty connectionId means no connection is selected. */
  connectionId: string;
  database: string;
  schema?: string;
  contextLabel?: string;
}>();

const emit = defineEmits<{
  (e: "update:open", value: boolean): void;
  (e: "open-in-editor", sql: string, target?: { database: string; schema?: string }): void;
}>();

const MAX_PREVIEW_ROWS = 200;
const SUGGESTIONS = ["Show the 10 largest tables by row count", "Which tables have no primary key?", "Summarize this schema in plain words", "Find rows created in the last 7 days"];

const settings = useSettingsStore();
const question = ref("");
const inputRef = ref<HTMLTextAreaElement | null>(null);
const asking = ref(false);
const answer = ref<AiAskAnswer | null>(null);
const sqlDraft = ref("");
const error = ref("");
const running = ref(false);
const result = ref<QueryResult | null>(null);
const runError = ref("");
const view = ref<"ask" | "verified" | "dashboard" | "index">("ask");
const resultTab = ref<"table" | "chart">("table");
const verified = ref(false);
const savingVerified = ref(false);
const pinned = ref(false);
const pinning = ref(false);

const activeConfig = computed(() => {
  if (!settings.activeModel) return null;
  const item = settings.aiConfigs.find((c) => c.id === settings.activeModel!.configId);
  if (!item || !isAiConfigModelCandidate(item, getAiProviderPreset(item.provider, item.endpoint).requiresApiKey, isTauriRuntime())) return null;
  return normalizeAiConfig({ ...item, model: settings.activeModel.modelId, runtimeEffort: runtimeEffortFromPreference(settings.activeEffort) });
});

const canRun = computed(() => !!props.connectionId && sqlDraft.value.trim().length > 0 && !running.value);
const chartSpec = computed(() => (result.value ? suggestChart(result.value) : null));
const previewRows = computed(() => result.value?.rows.slice(0, MAX_PREVIEW_ROWS) ?? []);

watch(
  () => props.open,
  async (open) => {
    if (!open) return;
    view.value = "ask";
    question.value = "";
    answer.value = null;
    result.value = null;
    error.value = "";
    runError.value = "";
    await nextTick();
    inputRef.value?.focus();
  },
);

async function ask(text = question.value) {
  const value = text.trim();
  if (!value || asking.value) return;
  question.value = value;
  error.value = "";
  runError.value = "";
  result.value = null;
  if (!props.connectionId) {
    error.value = "Select a connection first. Ask needs a database to read the schema from.";
    return;
  }
  if (!activeConfig.value) {
    error.value = "No AI model is configured. Add one in Settings → AI.";
    return;
  }
  asking.value = true;
  try {
    const response = await aiAsk({ connectionId: props.connectionId, database: props.database, schema: props.schema, question: value, config: activeConfig.value });
    answer.value = response;
    verified.value = false;
    pinned.value = false;
    sqlDraft.value = response.sql;
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
  } finally {
    asking.value = false;
  }
}

async function run() {
  if (!canRun.value) return;
  running.value = true;
  runError.value = "";
  try {
    result.value = null;
    result.value = await executeQuery(props.connectionId, props.database, sqlDraft.value, props.schema, undefined, { maxRows: MAX_PREVIEW_ROWS });
    resultTab.value = suggestChart(result.value) ? "chart" : "table";
  } catch (e) {
    result.value = null;
    runError.value = e instanceof Error ? e.message : String(e);
  } finally {
    running.value = false;
  }
}

async function saveVerified() {
  if (verified.value || savingVerified.value || !answer.value) return;
  savingVerified.value = true;
  runError.value = "";
  try {
    await aiSaveVerifiedQuery({ id: uuid(), connectionId: props.connectionId, database: props.database, schema: props.schema ?? "", question: question.value.trim(), sql: sqlDraft.value.trim(), createdAt: "" });
    verified.value = true;
  } catch (e) {
    runError.value = e instanceof Error ? e.message : String(e);
  } finally {
    savingVerified.value = false;
  }
}

async function pin() {
  if (pinned.value || pinning.value || !answer.value) return;
  pinning.value = true;
  runError.value = "";
  try {
    await aiPinDashboardTile({ id: uuid(), connectionId: props.connectionId, database: props.database, schema: props.schema ?? "", title: question.value.trim(), question: question.value.trim(), sql: sqlDraft.value.trim(), position: 0, createdAt: "" });
    pinned.value = true;
  } catch (e) {
    runError.value = e instanceof Error ? e.message : String(e);
  } finally {
    pinning.value = false;
  }
}

function openTileInEditor(payload: { sql: string; database: string; schema?: string }) {
  emit("open-in-editor", payload.sql, { database: payload.database, schema: payload.schema });
  emit("update:open", false);
}

function askAgain(text: string) {
  view.value = "ask";
  void ask(text);
}

function openSqlInEditor(sql: string) {
  emit("open-in-editor", sql);
  emit("update:open", false);
}

function backToQuestion() {
  answer.value = null;
  result.value = null;
  runError.value = "";
  void nextTick(() => inputRef.value?.focus());
}

function openInEditor() {
  emit("open-in-editor", sqlDraft.value);
  emit("update:open", false);
}

async function copySql() {
  try {
    await navigator.clipboard.writeText(sqlDraft.value);
  } catch {
    // Clipboard access can be denied; the SQL stays selectable in the box.
  }
}

function onQuestionKeydown(e: KeyboardEvent) {
  if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
    e.preventDefault();
    void ask();
  }
}

function onSqlKeydown(e: KeyboardEvent) {
  if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
    e.preventDefault();
    void run();
  }
}

function cell(value: string | number | boolean | null): string {
  return value === null ? "NULL" : String(value);
}
</script>

<template>
  <Dialog :open="open" @update:open="emit('update:open', $event)">
    <DialogContent class="quill-ask-bar max-h-[85vh] gap-0 p-0" :class="view === 'dashboard' ? 'max-w-6xl' : answer ? 'max-w-4xl' : 'max-w-2xl'" :show-close-button="false">
      <DialogTitle class="sr-only">Ask your data</DialogTitle>

      <template v-if="view === 'ask'">
        <div class="flex items-start gap-3 px-5 pt-5 pb-3">
          <Loader2 v-if="asking" class="mt-1 h-5 w-5 shrink-0 animate-spin text-primary" />
          <Sparkles v-else class="mt-1 h-5 w-5 shrink-0 text-primary" />
          <textarea
            ref="inputRef"
            v-model="question"
            :rows="answer ? 1 : 2"
            :disabled="asking"
            class="min-h-8 w-full resize-none bg-transparent text-lg leading-snug outline-none placeholder:text-muted-foreground/70"
            placeholder="Ask your data…"
            aria-label="Ask your data"
            @keydown="onQuestionKeydown"
          />
        </div>

        <p v-if="error" class="mx-5 mb-3 rounded-lg bg-destructive/10 px-3 py-2 text-sm text-destructive" role="alert">{{ error }}</p>

        <div v-if="!answer" class="flex flex-wrap gap-1.5 px-5 pb-3">
          <button v-for="s in SUGGESTIONS" :key="s" type="button" :disabled="asking" class="rounded-full bg-muted px-3 py-1 text-xs text-muted-foreground transition-colors hover:bg-accent hover:text-foreground disabled:opacity-50" @click="ask(s)">
            {{ s }}
          </button>
        </div>

        <div v-else class="min-h-0 space-y-3 overflow-y-auto px-5 pb-4" data-ask-answer>
          <p v-if="answer.explanation" class="text-sm leading-relaxed">{{ answer.explanation }}</p>

          <ul v-if="answer.assumptions.length" class="list-disc space-y-0.5 pl-5 text-xs text-muted-foreground">
            <li v-for="a in answer.assumptions" :key="a">{{ a }}</li>
          </ul>

          <div v-if="answer.tablesUsed.length" class="flex flex-wrap items-center gap-1.5">
            <span class="text-xs text-muted-foreground">Tables used</span>
            <span v-for="t in answer.tablesUsed" :key="t" class="rounded-full bg-accent px-2.5 py-0.5 font-mono text-xs text-accent-foreground">{{ t }}</span>
          </div>

          <textarea v-model="sqlDraft" rows="6" spellcheck="false" class="w-full resize-y rounded-lg border border-border bg-muted/40 p-3 font-mono text-xs leading-relaxed outline-none focus-visible:border-primary" aria-label="Generated SQL" @keydown="onSqlKeydown" />

          <div class="flex flex-wrap items-center gap-2">
            <button type="button" :disabled="!canRun" class="inline-flex h-8 items-center gap-1.5 rounded-lg bg-primary px-3 text-sm font-medium text-primary-foreground transition-opacity disabled:opacity-50" @click="run">
              <Loader2 v-if="running" class="h-3.5 w-3.5 animate-spin" />
              <Play v-else class="h-3.5 w-3.5" />
              {{ result ? "Run again" : "Run" }}
            </button>
            <button type="button" class="inline-flex h-8 items-center gap-1.5 rounded-lg bg-muted px-3 text-sm transition-colors hover:bg-accent" @click="openInEditor"><SquareTerminal class="h-3.5 w-3.5" />Open in editor</button>
            <button type="button" :disabled="verified || savingVerified" class="inline-flex h-8 items-center gap-1.5 rounded-lg px-3 text-sm transition-colors disabled:opacity-100" :class="verified ? 'bg-success-bg text-success' : 'bg-muted hover:bg-accent'" @click="saveVerified">
              <Loader2 v-if="savingVerified" class="h-3.5 w-3.5 animate-spin" />
              <BadgeCheck v-else class="h-3.5 w-3.5" />
              {{ verified ? "Saved as verified" : "Save as verified" }}
            </button>
            <button type="button" :disabled="pinned || pinning || !canRun" class="inline-flex h-8 items-center gap-1.5 rounded-lg px-3 text-sm transition-colors disabled:opacity-100" :class="pinned ? 'bg-success-bg text-success' : 'bg-muted hover:bg-accent disabled:opacity-50'" @click="pin">
              <Loader2 v-if="pinning" class="h-3.5 w-3.5 animate-spin" />
              <Pin v-else class="h-3.5 w-3.5" />
              {{ pinned ? "Pinned" : "Pin to dashboard" }}
            </button>
            <button type="button" class="inline-flex h-8 items-center gap-1.5 rounded-lg bg-muted px-3 text-sm transition-colors hover:bg-accent" @click="copySql"><Copy class="h-3.5 w-3.5" />Copy</button>
            <button type="button" class="ml-auto inline-flex h-8 items-center gap-1.5 rounded-lg px-3 text-sm text-muted-foreground transition-colors hover:bg-muted" @click="backToQuestion"><RotateCcw class="h-3.5 w-3.5" />New question</button>
          </div>

          <p v-if="answer.verifiedExamples > 0" class="text-xs text-muted-foreground">Guided by {{ answer.verifiedExamples }} verified {{ answer.verifiedExamples === 1 ? "query" : "queries" }} you saved earlier.</p>
          <p v-if="answer.attempts > 1" class="text-xs text-muted-foreground">The first draft was rejected as unsafe, so it was corrected automatically.</p>
          <p v-if="runError" class="rounded-lg bg-destructive/10 px-3 py-2 text-sm text-destructive" role="alert">{{ runError }}</p>

          <div v-if="result" class="overflow-hidden rounded-lg border border-border">
            <div v-if="chartSpec" class="flex gap-1 border-b border-border bg-muted/40 p-1" role="tablist" aria-label="Result view">
              <button
                v-for="tab in ['table', 'chart'] as const"
                :key="tab"
                type="button"
                role="tab"
                :aria-selected="resultTab === tab"
                class="rounded-md px-3 py-1 text-xs capitalize transition-colors"
                :class="resultTab === tab ? 'bg-card font-medium shadow-sm' : 'text-muted-foreground hover:text-foreground'"
                @click="resultTab = tab"
              >
                {{ tab }}
              </button>
            </div>
            <div v-if="chartSpec && resultTab === 'chart'" class="p-3"><AskChart :spec="chartSpec" /></div>
            <div v-else class="max-h-72 overflow-auto">
              <table class="w-full border-collapse text-xs">
                <thead class="sticky top-0 bg-muted">
                  <tr>
                    <th v-for="c in result.columns" :key="c" class="whitespace-nowrap border-b border-border px-3 py-1.5 text-left font-medium">{{ c }}</th>
                  </tr>
                </thead>
                <tbody>
                  <tr v-for="(row, i) in previewRows" :key="i" class="odd:bg-muted/30">
                    <td v-for="(value, j) in row" :key="j" class="max-w-64 truncate whitespace-nowrap px-3 py-1 font-mono" :class="value === null ? 'text-muted-foreground/60 italic' : ''">{{ cell(value) }}</td>
                  </tr>
                </tbody>
              </table>
            </div>
            <div class="border-t border-border bg-muted/40 px-3 py-1.5 text-xs text-muted-foreground">{{ result.rows.length > MAX_PREVIEW_ROWS || result.truncated ? `First ${MAX_PREVIEW_ROWS} rows` : `${result.rows.length} rows` }} · {{ result.execution_time_ms }} ms</div>
          </div>
        </div>
      </template>
      <div v-else class="flex items-center gap-2 px-5 pt-5 pb-3">
        <LayoutDashboard v-if="view === 'dashboard'" class="h-5 w-5 text-primary" />
        <Database v-else-if="view === 'index'" class="h-5 w-5 text-primary" />
        <BadgeCheck v-else class="h-5 w-5 text-primary" />
        <h2 class="text-lg font-semibold tracking-tight">{{ view === "dashboard" ? "Dashboard" : view === "index" ? "Schema index" : "Verified queries" }}</h2>
      </div>
      <SchemaIndexView v-if="view === 'index'" :connection-id="connectionId" :database="database" :schema="schema" />
      <DashboardView v-if="view === 'dashboard'" :connection-id="connectionId" @open-in-editor="openTileInEditor" />
      <VerifiedQueriesList v-if="view === 'verified'" :connection-id="connectionId" @open-in-editor="openSqlInEditor" @ask-again="askAgain" />

      <div class="flex items-center justify-between border-t border-border/60 px-5 py-2.5 text-xs text-muted-foreground">
        <span class="flex min-w-0 items-center gap-3">
          <span class="truncate">{{ contextLabel ? `Asking ${contextLabel}` : "No connection selected" }}</span>
          <button v-if="view !== 'ask'" type="button" class="shrink-0 rounded-md px-2 py-0.5 transition-colors hover:bg-muted hover:text-foreground" @click="view = 'ask'">Back to Ask</button>
          <template v-else>
            <button type="button" class="shrink-0 rounded-md px-2 py-0.5 transition-colors hover:bg-muted hover:text-foreground" @click="view = 'dashboard'">Dashboard</button>
            <button type="button" class="shrink-0 rounded-md px-2 py-0.5 transition-colors hover:bg-muted hover:text-foreground" @click="view = 'verified'">Verified queries</button>
            <button type="button" class="shrink-0 rounded-md px-2 py-0.5 transition-colors hover:bg-muted hover:text-foreground" @click="view = 'index'">Schema index</button>
          </template>
        </span>
        <span class="flex items-center gap-1.5"><kbd class="rounded bg-muted px-1.5 py-0.5 font-sans">Esc</kbd> close <CornerDownLeft class="ml-2 h-3 w-3" /> ask</span>
      </div>
    </DialogContent>
  </Dialog>
</template>
