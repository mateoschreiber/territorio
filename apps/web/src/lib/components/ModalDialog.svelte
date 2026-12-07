<script lang="ts">
	import type { Snippet } from 'svelte';
	import { X } from '@lucide/svelte';

	let {
		open = $bindable(false),
		title,
		subtitle = '',
		size = 'md',
		variant = 'modal',
		onclose,
		children
	}: {
		open: boolean;
		title: string;
		subtitle?: string;
		size?: 'sm' | 'md' | 'lg' | 'xl';
		variant?: 'modal' | 'sheet';
		onclose?: () => void;
		children: Snippet;
	} = $props();

	const titleId = `dlg-${Math.random().toString(36).slice(2, 9)}`;
	let dialogEl: HTMLDialogElement | undefined = $state();
	let pressedOutside = false;

	$effect(() => {
		const el = dialogEl;
		if (!el) return;
		if (open && !el.open) {
			el.showModal();
		} else if (!open && el.open) {
			el.close();
		}
	});

	function handleClose() {
		if (dialogEl) dialogEl.returnValue = '';
		onclose?.();
		if (open) open = false;
	}

	function isOutside(e: PointerEvent, el: HTMLDialogElement): boolean {
		const r = el.getBoundingClientRect();
		return e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom;
	}

	function handlePointerDown(e: PointerEvent) {
		if (!dialogEl || 'closedBy' in HTMLDialogElement.prototype) return;
		pressedOutside = isOutside(e, dialogEl);
	}

	function handlePointerUp(e: PointerEvent) {
		if (!dialogEl || 'closedBy' in HTMLDialogElement.prototype) return;
		if (pressedOutside && isOutside(e, dialogEl)) {
			dialogEl.close();
		}
		pressedOutside = false;
	}

	const widthClass = $derived(
		variant === 'sheet'
			? 'w-full max-w-full sm:max-w-2xl'
			: size === 'sm'
				? 'max-w-none w-[min(420px,calc(100vw-2rem))]'
				: size === 'lg'
					? 'max-w-none w-[min(720px,calc(100vw-2rem))]'
					: size === 'xl'
						? 'max-w-none w-[min(960px,calc(100vw-2rem))]'
						: 'max-w-none w-[min(540px,calc(100vw-2rem))]'
	);

	const positionClass = $derived(
		variant === 'sheet'
			? 'mt-auto mb-0 mx-auto rounded-t-2xl sm:my-auto sm:rounded-2xl max-h-[90dvh]'
			: 'm-auto rounded-2xl max-h-[88dvh]'
	);
</script>

<dialog
	bind:this={dialogEl}
	closedby="any"
	aria-labelledby={titleId}
	onclose={handleClose}
	onpointerdown={handlePointerDown}
	onpointerup={handlePointerUp}
	class="{widthClass} {positionClass} overflow-y-auto border border-border bg-surface p-0 text-ink shadow-(--shadow-float)"
>
	<header class="sticky top-0 z-10 flex items-start justify-between gap-3 border-b border-border bg-surface px-5 py-4">
		<div class="min-w-0">
			<h1 id={titleId} class="font-display text-lg font-bold tracking-tight text-ink">
				{title}
			</h1>
			{#if subtitle}
				<p class="mt-0.5 text-xs text-ink-muted">{subtitle}</p>
			{/if}
		</div>
		<button
			type="button"
			onclick={() => dialogEl?.close()}
			aria-label="Cerrar"
			class="touch-target -mr-1.5 -mt-1 inline-flex h-9 w-9 shrink-0 items-center justify-center rounded-lg text-ink-muted transition hover:bg-surface-subtle hover:text-ink"
		>
			<X class="h-4 w-4" aria-hidden="true" />
		</button>
	</header>

	<div class="px-5 py-4 {variant === 'sheet' ? 'pb-[max(1rem,env(safe-area-inset-bottom,0px))]' : ''}">
		{@render children()}
	</div>
</dialog>
