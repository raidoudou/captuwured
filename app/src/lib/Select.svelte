<script lang="ts" generics="T">
  import { tick, type Snippet } from 'svelte'

  import Icon from './Icon.svelte'

  // A list to choose from, drawn as the ComboBox of Windows 11 (the native
  // `<select>` opens a pop-up of the system that no style reaches): a
  // button of 32 px with its chevron; its list opens over it, the chosen
  // entry on the button, as in Windows, with the accent pill on the chosen
  // entry. Keyboard: Up / Down change the choice, Alt + Down, F4, Enter or
  // Space open the list; in it the arrows, Home / End and the first letter
  // move, Enter or Space choose, Escape and Tab close.
  //
  // With `onchange`, the choice is only told (the caller decides whether
  // `value` follows); without it, `value` takes it.
  let {
    value = $bindable(),
    options,
    id,
    label,
    labelledby,
    describedby,
    display,
    lead,
    disabled = false,
    invalid = false,
    class: extra = '',
    onchange,
  }: {
    value: T
    options: readonly { value: T; label: string }[]
    id?: string
    /// The name of the list when no `<label>` names it.
    label?: string
    labelledby?: string
    describedby?: string
    /// The text of the button, when it is not the label of the choice.
    display?: string
    /// Before the text of the button (a name, an icon).
    lead?: Snippet
    disabled?: boolean
    invalid?: boolean
    class?: string
    onchange?: (next: T) => void
  } = $props()

  const uid = $props.id()
  let button = $state<HTMLButtonElement>()
  let list = $state<HTMLDivElement>()
  let open = $state(false)
  let active = $state(0)

  let index = $derived(options.findIndex((o) => o.value === value))
  let text = $derived(display ?? options[index]?.label ?? '')

  function choose(i: number) {
    const next = options[i]
    if (!next || next.value === value) return
    if (onchange) onchange(next.value)
    else value = next.value
  }

  async function show() {
    if (disabled || !list || !button) return
    active = Math.max(0, index)
    open = true
    list.showPopover()
    await tick()
    place()
    list.focus({ preventScroll: true })
  }

  function hide(focusButton = true) {
    if (list?.matches(':popover-open')) list.hidePopover()
    open = false
    if (focusButton) button?.focus()
  }

  /// Over the button, the chosen entry on it (as Windows 11 does), kept in
  /// the window.
  function place() {
    if (!list || !button) return
    const box = button.getBoundingClientRect()
    const item = list.querySelector<HTMLElement>(`[data-i="${active}"]`)
    list.style.minWidth = `${box.width + 8}px`
    list.style.left = `${Math.max(8, Math.min(box.left - 4, innerWidth - list.offsetWidth - 8))}px`
    list.scrollTop = 0
    const room = innerHeight - 16
    if (list.scrollHeight > list.clientHeight && item) {
      // Too long for the window: the list scrolls to the chosen entry.
      list.scrollTop = item.offsetTop - list.clientHeight / 2 + item.offsetHeight / 2
    }
    const within = item ? item.offsetTop - list.scrollTop + item.offsetHeight / 2 : 0
    const top = box.top + box.height / 2 - within
    list.style.top = `${Math.max(8, Math.min(top, 8 + room - list.offsetHeight))}px`
  }

  function buttonKey(event: KeyboardEvent) {
    if ((event.key === 'ArrowDown' && event.altKey) || event.key === 'F4') {
      event.preventDefault()
      void show()
    } else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault()
      choose(Math.min(options.length - 1, Math.max(0, index + (event.key === 'ArrowDown' ? 1 : -1))))
    }
  }

  function listKey(event: KeyboardEvent) {
    // A key pressed in the list is for the list: the page has shortcuts of one
    // letter (the editor cuts with S).
    if (!event.ctrlKey && !event.altKey && !event.metaKey) event.stopPropagation()
    const last = options.length - 1
    const moves: Record<string, number> = {
      ArrowDown: Math.min(last, active + 1),
      ArrowUp: Math.max(0, active - 1),
      Home: 0,
      End: last,
      PageDown: Math.min(last, active + 8),
      PageUp: Math.max(0, active - 8),
    }
    if (event.key in moves) {
      event.preventDefault()
      active = moves[event.key]
      list?.querySelector(`[data-i="${active}"]`)?.scrollIntoView({ block: 'nearest' })
    } else if (event.key === 'Enter' || event.key === ' ') {
      event.preventDefault()
      choose(active)
      hide()
    } else if (event.key === 'Escape') {
      // Only the list closes (the page would also clear its selection).
      event.preventDefault()
      event.stopPropagation()
      hide()
    } else if (event.key === 'Tab') {
      event.preventDefault()
      hide()
    } else if (event.key.length === 1 && /\S/.test(event.key) && !event.ctrlKey && !event.metaKey) {
      // The next entry that starts with this letter.
      const key = event.key.toLocaleLowerCase()
      for (let step = 1; step <= options.length; step++) {
        const i = (active + step) % options.length
        if (options[i].label.toLocaleLowerCase().startsWith(key)) {
          active = i
          list?.querySelector(`[data-i="${i}"]`)?.scrollIntoView({ block: 'nearest' })
          break
        }
      }
    }
  }

  /// Closed by a click elsewhere (the popover does it).
  function toggled(event: ToggleEvent) {
    if (event.newState === 'closed') open = false
  }
</script>

<svelte:window onresize={() => open && hide(false)} />

<button
  bind:this={button}
  {id}
  type="button"
  data-part="select"
  class="sel {extra}"
  class:open
  class:invalid
  {disabled}
  aria-haspopup="listbox"
  aria-expanded={open}
  aria-controls="{uid}-list"
  aria-label={label}
  aria-labelledby={labelledby}
  aria-describedby={describedby}
  onclick={() => (open ? hide() : void show())}
  onkeydown={buttonKey}
>
  {@render lead?.()}<span class="txt" data-part="select-text">{text}</span><Icon name="chev" size={12} />
</button>

<div
  bind:this={list}
  id="{uid}-list"
  class="list"
  data-part="select-menu"
  popover="auto"
  role="listbox"
  tabindex="-1"
  aria-label={label}
  aria-labelledby={labelledby ?? (id && !label ? id : undefined)}
  aria-activedescendant={open ? `${uid}-o${active}` : undefined}
  onkeydown={listKey}
  ontoggle={toggled}
>
  {#each options as option, i (i)}
    <div
      id="{uid}-o{i}"
      class="opt"
      data-part="select-option"
      class:on={i === index}
      class:active={open && i === active}
      role="option"
      tabindex="-1"
      aria-selected={i === index}
      data-i={i}
      onpointermove={() => (active = i)}
      onclick={() => {
        choose(i)
        hide()
      }}
      onkeydown={() => {}}
    >
      {option.label}
    </div>
  {/each}
</div>

<style>
  @layer base {
    /* Placed by script (left, top) over its button, scrolled by script to
       the chosen entry. */
    .list {
      position: fixed !important;
      /* Not `inset`: its `!important` would beat the left and top of the
         script, and the list would open in the corner of the window. */
      right: auto !important;
      bottom: auto !important;
      margin: 0 !important;
      overflow-y: auto !important;
    }
  }

  @layer windows11 {
    .sel {
      height: 32px;
      min-width: 0;
      display: inline-flex;
      align-items: center;
      gap: 8px;
      padding: 0 11px 0 12px;
      background: var(--ctl);
      color: var(--tx);
      border: 1px solid var(--ctl-line);
      border-top-color: var(--ctl-top);
      border-bottom-color: var(--ctl-bottom);
      border-radius: var(--radius-ctl);
      font-size: 14px;
      text-align: left;
      white-space: nowrap;
    }

    .sel:hover:not(:disabled),
    .sel.open {
      background: var(--ctl-hover);
    }

    .sel:disabled {
      opacity: 0.5;
      cursor: default;
    }

    .sel.invalid {
      border-color: var(--danger);
    }

    .txt {
      flex: 1;
      min-width: 0;
      overflow: hidden;
      text-overflow: ellipsis;
    }

    .sel :global(.ic) {
      color: var(--mut);
    }

    /* The list: a flyout of Windows 11, corner of 8 px, its entries of
       32 px with the corner of 4 px. */
    .list {
      margin: 0;
      max-height: calc(100vh - 16px);
      padding: 4px 0;
      background: var(--menu);
      color: var(--tx);
      border: 1px solid var(--card-line);
      border-radius: var(--radius-card);
      box-shadow: var(--shadow-menu);
      font-size: 14px;
    }

    .list:focus-visible {
      outline: 0;
    }

    .opt {
      position: relative;
      height: 32px;
      display: flex;
      align-items: center;
      margin: 2px 4px;
      padding: 0 12px;
      border-radius: var(--radius-ctl);
      white-space: nowrap;
      cursor: default;
    }

    .opt.active {
      background: var(--hover);
    }

    .opt.on {
      background: var(--selected);
    }

    .opt.on::before {
      content: '';
      position: absolute;
      left: 0;
      top: 50%;
      height: 16px;
      margin-top: -8px;
      width: 3px;
      border-radius: 2px;
      background: var(--acc);
    }

    .list:focus-visible .opt.active {
      outline: 2px solid var(--tx);
      outline-offset: -2px;
    }
  }
</style>
