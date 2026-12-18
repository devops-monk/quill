<script setup lang="ts">
import { computed } from "vue";
import { use } from "echarts/core";
import { CanvasRenderer } from "echarts/renderers";
import { BarChart, LineChart, PieChart } from "echarts/charts";
import { GridComponent, LegendComponent, TooltipComponent } from "echarts/components";
import VChart from "vue-echarts";
import { useTheme } from "@/composables/useTheme";
import type { ChartSpec } from "@/lib/ask/autoChart";

use([CanvasRenderer, BarChart, LineChart, PieChart, GridComponent, LegendComponent, TooltipComponent]);

const props = defineProps<{ spec: ChartSpec; height?: number }>();

const { isDark } = useTheme();

const PALETTE_LIGHT = ["#007aff", "#af52de", "#ff9f0a", "#30d158", "#ff453a"];
const PALETTE_DARK = ["#0a84ff", "#bf5af2", "#ff9f0a", "#30d158", "#ff453a"];

const option = computed(() => {
  const dark = isDark.value;
  const text = dark ? "#a1a1aa" : "#6e6e73";
  const line = dark ? "rgba(255,255,255,0.10)" : "rgba(0,0,0,0.08)";
  const color = dark ? PALETTE_DARK : PALETTE_LIGHT;
  const { spec } = props;

  if (spec.kind === "pie") {
    return {
      animation: false,
      color,
      tooltip: { trigger: "item", valueFormatter: (value: number) => String(value) },
      legend: { bottom: 0, textStyle: { color: text, fontSize: 11 } },
      series: [
        {
          type: "pie",
          radius: ["42%", "68%"],
          center: ["50%", "45%"],
          itemStyle: { borderRadius: 6, borderColor: dark ? "#1c1c1e" : "#fff", borderWidth: 2 },
          label: { color: text, fontSize: 11 },
          data: spec.labels.map((name, i) => ({ name, value: spec.series[0].data[i] })),
        },
      ],
    };
  }

  return {
    animation: false,
    color,
    grid: { left: 8, right: 16, top: spec.series.length > 1 ? 32 : 16, bottom: 8, containLabel: true },
    legend: spec.series.length > 1 ? { top: 0, textStyle: { color: text, fontSize: 11 }, itemHeight: 8, itemWidth: 12 } : undefined,
    tooltip: { trigger: "axis", axisPointer: { type: spec.kind === "bar" ? "shadow" : "line" } },
    xAxis: {
      type: "category",
      data: spec.labels,
      boundaryGap: spec.kind === "bar",
      axisLine: { lineStyle: { color: line } },
      axisLabel: { color: text, fontSize: 10, hideOverlap: true },
    },
    yAxis: { type: "value", axisLabel: { color: text, fontSize: 10 }, splitLine: { lineStyle: { color: line } } },
    series: spec.series.map((series) => ({
      name: series.name,
      type: spec.kind,
      data: series.data,
      ...(spec.kind === "bar" ? { itemStyle: { borderRadius: [4, 4, 0, 0] }, barMaxWidth: 36 } : { smooth: true, showSymbol: spec.labels.length <= 40 }),
    })),
  };
});
</script>

<template>
  <div data-ask-chart>
    <VChart :option="option" autoresize :style="{ height: `${height ?? 260}px`, width: '100%' }" />
    <p v-if="spec.truncated" class="px-1 pt-1 text-xs text-muted-foreground">Showing the first {{ spec.labels.length }} rows. Open in the editor for the full result.</p>
  </div>
</template>
