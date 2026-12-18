<script setup lang="ts">
import { nextTick, ref, watch } from "vue";
import { Sparkles, CornerDownLeft } from "@lucide/vue";
import { Dialog, DialogContent, DialogTitle } from "@/components/ui/dialog";

const props = defineProps<{
  open: boolean;
  /** Name of the connection / database the question will run against. */
  contextLabel?: string;
}>();

const emit = defineEmits<{
  (e: "update:open", value: boolean): void;
  (e: "submit", question: string): void;
}>();

const question = ref("");
const inputRef = ref<HTMLTextAreaElement | null>(null);

const SUGGESTIONS = ["Show the 10 largest tables by row count", "Which tables have no primary key?", "Summarize this schema in plain words", "Find rows created in the last 7 days"];

watch(
  () => props.open,
  async (open) => {
    if (!open) return;
    question.value = "";
    await nextTick();
    inputRef.value?.focus();
  },
);

function submit(text = question.value) {
  const value = text.trim();
  if (!value) return;
  emit("submit", value);
  emit("update:open", false);
}

function onKeydown(e: KeyboardEvent) {
  if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
    e.preventDefault();
    submit();
  }
}
</script>

<template>
  <Dialog :open="open" @update:open="emit('update:open', $event)">
    <DialogContent class="quill-ask-bar max-w-2xl gap-0 p-0" :show-close-button="false">
      <DialogTitle class="sr-only">Ask your data</DialogTitle>
      <div class="flex items-start gap-3 px-5 pt-5 pb-3">
        <Sparkles class="mt-1 h-5 w-5 shrink-0 text-primary" />
        <textarea ref="inputRef" v-model="question" rows="2" class="min-h-12 w-full resize-none bg-transparent text-lg leading-snug outline-none placeholder:text-muted-foreground/70" placeholder="Ask your data…" aria-label="Ask your data" @keydown="onKeydown" />
      </div>
      <div class="flex flex-wrap gap-1.5 px-5 pb-3">
        <button v-for="s in SUGGESTIONS" :key="s" type="button" class="rounded-full bg-muted px-3 py-1 text-xs text-muted-foreground transition-colors hover:bg-accent hover:text-foreground" @click="submit(s)">
          {{ s }}
        </button>
      </div>
      <div class="flex items-center justify-between border-t border-border/60 px-5 py-2.5 text-xs text-muted-foreground">
        <span class="truncate">{{ contextLabel ? `Asking ${contextLabel}` : "No connection selected — answers will be general" }}</span>
        <span class="flex items-center gap-1.5"><kbd class="rounded bg-muted px-1.5 py-0.5 font-sans">Esc</kbd> close <CornerDownLeft class="ml-2 h-3 w-3" /> ask</span>
      </div>
    </DialogContent>
  </Dialog>
</template>
