<script lang="ts">
  import { fmt, t } from "../i18n/index.ts";
  import { stepped } from "../choices.ts";
  import Icon from "./Icon.svelte";
  import { cn } from "./cn.ts";

  /** A number chosen with two buttons, or with the arrow keys. Nothing is typed. */
  let {
    value = $bindable(),
    label,
    min,
    max,
    step = 1,
    format = (n: number) => fmt.number(n),
    disabled = false,
    onchange,
    class: klass = "",
  }: {
    value: number;
    label: string;
    min: number;
    max: number;
    step?: number;
    format?: (value: number) => string;
    disabled?: boolean;
    onchange?: (value: number) => void;
    class?: string;
  } = $props();

  function move(by: number) {
    const next = stepped(value, by, min, max);
    if (next === value || disabled) return;
    value = next;
    onchange?.(next);
  }

  function onkey(event: KeyboardEvent) {
    const by =
      event.key === "ArrowUp" || event.key === "ArrowRight" ? step
      : event.key === "ArrowDown" || event.key === "ArrowLeft" ? -step
      : event.key === "PageUp" ? step * 10
      : event.key === "PageDown" ? -step * 10
      : event.key === "Home" ? min - value
      : event.key === "End" ? max - value
      : null;
    if (by === null) return;
    event.preventDefault();
    move(by);
  }
</script>

<div class={cn("inline-flex shrink-0 items-center overflow-hidden rounded-lg border border-line bg-panel-2", disabled && "opacity-50", klass)}>
  <button type="button" class="grid size-8 place-items-center text-muted transition duration-150 hover:bg-hover hover:text-fg disabled:pointer-events-none disabled:opacity-40" tabindex="-1" disabled={disabled || value <= min} aria-label={t("ui.stepper.less")} onclick={() => move(-step)}><Icon name="minus" size={14} /></button>
  <div
    role="spinbutton"
    tabindex={disabled ? -1 : 0}
    aria-label={label}
    aria-valuenow={value}
    aria-valuemin={min}
    aria-valuemax={max}
    aria-valuetext={format(value)}
    aria-disabled={disabled || undefined}
    onkeydown={onkey}
    class="tnum min-w-16 px-2 text-center text-base font-semibold"
  >{format(value)}</div>
  <button type="button" class="grid size-8 place-items-center text-muted transition duration-150 hover:bg-hover hover:text-fg disabled:pointer-events-none disabled:opacity-40" tabindex="-1" disabled={disabled || value >= max} aria-label={t("ui.stepper.more")} onclick={() => move(step)}><Icon name="plus" size={14} /></button>
</div>
