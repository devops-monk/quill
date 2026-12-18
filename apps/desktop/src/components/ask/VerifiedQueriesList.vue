<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { BadgeCheck, ChevronRight, Copy, Loader2, Search, SquareTerminal, Trash2, Sparkles } from "@lucide/vue";
import { aiDeleteVerifiedQuery, aiListVerifiedQueries, type VerifiedQuery } from "@/lib/backend/api";
import { filterVerifiedQueries, sortVerifiedQueries } from "@/lib/ai/verifiedQueryFilter";

const props = defineProps<{ connectionId: string }>();

const emit = defineEmits<{
  (e: "open-in-editor", sql: string): void;
  (e: "ask-again", question: string): void;
  (e: "count", value: number): void;
}>();

const queries = ref<VerifiedQuery[]>([]);
const loading = ref(false);
const error = ref("");
const search = ref("");
const expandedId = ref<string | null>(null);
const confirmingId = ref<string | null>(null);

const visible = computed(() => sortVerifiedQueries(filterVerifiedQueries(queries.value, search.value)));

async function load() {
  if (!props.connectionId) {
    queries.value = [];
    return;
  }
  loading.value = true;
  error.value = "";
  try {
    queries.value = await aiListVerifiedQueries(props.connectionId);
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
  } finally {
    loading.value = false;
  }
}

async function remove(id: string) {
  if (confirmingId.value !== id) {
    confirmingId.value = id;
    return;
  }
  confirmingId.value = null;
  try {
    await aiDeleteVerifiedQuery(id);
    queries.value = queries.value.filter((query) => query.id !== id);
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
  }
}

async function copy(sql: string) {
  try {
    await navigator.clipboard.writeText(sql);
  } catch {
    // Clipboard access can be denied; the SQL stays selectable on screen.
  }
}

function toggle(id: string) {
  expandedId.value = expandedId.value === id ? null : id;
  confirmingId.value = null;
}

function dateLabel(value: string): string {
  return value ? value.slice(0, 10) : "";
}

watch(() => props.connectionId, load);
watch(
  () => queries.value.length,
  (count) => emit("count", count),
);
onMounted(load);
defineExpose({ reload: load });
</script>

<template>
  <div class="min-h-0 space-y-3 overflow-y-auto px-5 pb-4" data-verified-queries>
    <div class="relative">
      <Search class="pointer-events-none absolute top-1/2 left-3 h-3.5 w-3.5 -translate-y-1/2 text-muted-foreground" />
      <input v-model="search" type="search" placeholder="Search verified queries" aria-label="Search verified queries" class="h-9 w-full rounded-lg border border-border bg-transparent pr-3 pl-9 text-sm outline-none focus-visible:border-primary" />
    </div>

    <p v-if="error" class="rounded-lg bg-destructive/10 px-3 py-2 text-sm text-destructive" role="alert">{{ error }}</p>

    <div v-if="loading" class="flex items-center justify-center gap-2 py-8 text-sm text-muted-foreground"><Loader2 class="h-4 w-4 animate-spin" />Loading…</div>

    <div v-else-if="!connectionId" class="py-8 text-center text-sm text-muted-foreground">Select a connection to see its verified queries.</div>

    <div v-else-if="!queries.length" class="flex flex-col items-center gap-2 py-8 text-center text-sm text-muted-foreground">
      <BadgeCheck class="h-6 w-6 text-primary" />
      <p class="font-medium text-foreground">No verified queries yet</p>
      <p class="max-w-sm">After Ask answers a question correctly, choose “Save as verified”. Quill will reuse it as an example the next time you ask something similar.</p>
    </div>

    <p v-else-if="!visible.length" class="py-6 text-center text-sm text-muted-foreground">No verified query matches “{{ search }}”.</p>

    <ul v-else class="space-y-1.5">
      <li v-for="query in visible" :key="query.id" class="rounded-lg border border-border">
        <button type="button" class="flex w-full items-center gap-2 px-3 py-2 text-left" :aria-expanded="expandedId === query.id" @click="toggle(query.id)">
          <ChevronRight class="h-3.5 w-3.5 shrink-0 text-muted-foreground transition-transform" :class="{ 'rotate-90': expandedId === query.id }" />
          <span class="min-w-0 flex-1 truncate text-sm">{{ query.question }}</span>
          <span class="shrink-0 text-xs text-muted-foreground">{{ dateLabel(query.createdAt) }}</span>
        </button>
        <div v-if="expandedId === query.id" class="space-y-2 border-t border-border/60 px-3 py-2.5">
          <pre class="max-h-48 overflow-auto rounded-md bg-muted/40 p-2.5 font-mono text-xs leading-relaxed whitespace-pre-wrap">{{ query.sql }}</pre>
          <div class="flex flex-wrap items-center gap-1.5">
            <button type="button" class="inline-flex h-7 items-center gap-1.5 rounded-md bg-muted px-2.5 text-xs transition-colors hover:bg-accent" @click="emit('ask-again', query.question)"><Sparkles class="h-3 w-3" />Ask again</button>
            <button type="button" class="inline-flex h-7 items-center gap-1.5 rounded-md bg-muted px-2.5 text-xs transition-colors hover:bg-accent" @click="emit('open-in-editor', query.sql)"><SquareTerminal class="h-3 w-3" />Open in editor</button>
            <button type="button" class="inline-flex h-7 items-center gap-1.5 rounded-md bg-muted px-2.5 text-xs transition-colors hover:bg-accent" @click="copy(query.sql)"><Copy class="h-3 w-3" />Copy</button>
            <button type="button" class="ml-auto inline-flex h-7 items-center gap-1.5 rounded-md px-2.5 text-xs transition-colors" :class="confirmingId === query.id ? 'bg-destructive text-white' : 'text-destructive hover:bg-destructive/10'" @click="remove(query.id)">
              <Trash2 class="h-3 w-3" />{{ confirmingId === query.id ? "Confirm delete" : "Delete" }}
            </button>
          </div>
        </div>
      </li>
    </ul>
  </div>
</template>
