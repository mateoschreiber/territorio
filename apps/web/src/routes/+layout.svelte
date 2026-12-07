<script lang="ts">
	import '../app.css';
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import {
		Compass,
		FolderKanban,
		Users,
		LogOut,
		ClipboardList,
		MapPin,
		ChevronDown
	} from '@lucide/svelte';
	import { session } from '$lib/session.svelte';
	import { roleLabel } from '$lib/format';

	let { children } = $props();

	onMount(async () => {
		if ('serviceWorker' in navigator) {
			navigator.serviceWorker
				.register('/sw.js', { updateViaCache: 'none' })
				.then((reg) => {
					reg.update().catch(() => {});
				})
				.catch(() => {});
		}
		await session.init();
	});

	$effect(() => {
		if (!session.initialized) return;
		const path = page.url.pathname;
		if (!session.user && path !== '/login') {
			goto('/login', { replaceState: true });
		} else if (session.user && path === '/login') {
			goto('/', { replaceState: true });
		}
	});

	async function handleLogout() {
		await session.logout();
		goto('/login', { replaceState: true });
	}

	function handleProjectSelect(event: Event) {
		const target = event.currentTarget as HTMLSelectElement;
		session.selectProject(target.value || null);
	}

	const isLoginPage = $derived(page.url.pathname === '/login');
	const isMapRoute = $derived(page.url.pathname === '/mapa');

	const navItems = $derived([
		{ href: '/', label: 'Inicio', icon: Compass },
		{ href: '/mapa', label: 'Mapa', icon: MapPin },
		{ href: '/encuestas', label: 'Encuestas', icon: ClipboardList },
		{ href: '/proyectos', label: 'Proyectos', icon: FolderKanban },
		...(session.isAdmin ? [{ href: '/cuentas', label: 'Cuentas', icon: Users }] : [])
	]);

	const userInitials = $derived.by(() => {
		const name = session.user?.display_name?.trim() ?? 'U';
		const parts = name.split(/\s+/).filter(Boolean);
		if (parts.length >= 2) return (parts[0][0] + parts[1][0]).toUpperCase();
		return name.slice(0, 2).toUpperCase();
	});
</script>

{#if !session.initialized}
	<div class="flex min-h-dvh items-center justify-center bg-canvas px-4">
		<div class="text-center">
			<div
				class="mx-auto mb-3 h-10 w-10 animate-pulse rounded-xl bg-brand/15 ring-1 ring-brand-border"
			></div>
			<p class="text-sm font-medium text-ink-muted">Verificando sesión…</p>
		</div>
	</div>
{:else if isLoginPage}
	{@render children()}
{:else if !session.user}
	<div class="flex min-h-dvh items-center justify-center bg-canvas px-4">
		<p class="text-sm font-medium text-ink-muted">Redirigiendo al acceso…</p>
	</div>
{:else}
	<a
		href="#contenido-principal"
		class="visually-hidden focus:fixed focus:top-3 focus:left-3 focus:z-50 focus:rounded-lg focus:bg-brand focus:px-4 focus:py-2 focus:text-sm focus:font-medium focus:text-white"
	>
		Saltar al contenido principal
	</a>

	<div class="flex bg-canvas text-ink {isMapRoute ? 'h-dvh overflow-hidden' : 'min-h-dvh'}">
		<!-- Desktop Sidebar -->
		<aside
			class="hidden w-60 shrink-0 flex-col border-r border-border bg-surface lg:flex"
			aria-label="Navegación principal"
		>
			<div class="px-4 pt-5 pb-3">
				<a href="/" class="flex items-center gap-2.5 rounded-lg px-1 py-0.5">
					<img src="/icons/icon.svg" alt="" class="h-8 w-8 rounded-lg" />
					<span class="font-display text-base font-bold tracking-tight text-ink">Territorio</span>
				</a>
			</div>

			<div class="px-3 pb-3">
				<label
					for="desktop-project-select"
					class="mb-1 block px-1 text-[10px] font-semibold tracking-wider text-ink-subtle uppercase"
				>
					Proyecto
				</label>
				<div class="relative">
					<select
						id="desktop-project-select"
						value={session.activeProjectId ?? ''}
						onchange={handleProjectSelect}
						disabled={session.projects.length === 0}
						class="touch-target w-full appearance-none rounded-xl border border-border bg-canvas pr-8 pl-3 text-[13px] font-semibold text-ink transition hover:border-border-strong disabled:opacity-60"
					>
						{#if session.projects.length === 0}
							<option value="">Sin proyectos</option>
						{:else}
							{#each session.projects as project (project.id)}
								<option value={project.id}>{project.name}</option>
							{/each}
						{/if}
					</select>
					<ChevronDown
						class="pointer-events-none absolute top-1/2 right-2.5 h-4 w-4 -translate-y-1/2 text-ink-subtle"
						aria-hidden="true"
					/>
				</div>
			</div>

			<nav class="flex-1 overflow-y-auto px-3 py-2" aria-label="Secciones disponibles">
				<ul class="space-y-1">
					{#each navItems as item (item.href)}
						{@const active =
							item.href === '/'
								? page.url.pathname === '/'
								: page.url.pathname.startsWith(item.href)}
						{@const Icon = item.icon}
						<li>
							<a
								href={item.href}
								aria-current={active ? 'page' : undefined}
								class="touch-target flex items-center gap-3 rounded-xl px-3 text-[13.5px] font-medium transition {active
									? 'bg-brand-soft font-semibold text-brand'
									: 'text-ink-muted hover:bg-surface-subtle hover:text-ink'}"
							>
								<Icon class="h-4 w-4 shrink-0" aria-hidden="true" />
								<span>{item.label}</span>
							</a>
						</li>
					{/each}
				</ul>
			</nav>

			<div class="border-t border-border p-3">
				<div class="flex items-center gap-2.5">
					<div
						class="flex h-9 w-9 shrink-0 items-center justify-center rounded-full border border-brand-border bg-brand-soft text-xs font-bold text-brand"
						aria-hidden="true"
					>
						{userInitials}
					</div>
					<div class="min-w-0 flex-1">
						<p class="truncate text-[13px] font-semibold text-ink">{session.user.display_name}</p>
						<p class="truncate text-[11px] text-ink-subtle">
							{roleLabel(session.user.role)}
						</p>
					</div>
					<button
						type="button"
						onclick={handleLogout}
						aria-label="Cerrar sesión"
						title="Cerrar sesión"
						class="inline-flex h-9 w-9 shrink-0 items-center justify-center rounded-lg border border-border bg-canvas text-ink-muted transition hover:bg-surface-subtle hover:text-ink"
					>
						<LogOut class="h-4 w-4" aria-hidden="true" />
					</button>
				</div>
			</div>
		</aside>

		<!-- Main content area -->
		<div class="flex min-w-0 flex-1 flex-col {isMapRoute ? 'min-h-0 overflow-hidden' : ''}">
			<!-- Mobile top header -->
			<header
				class="safe-top sticky top-0 z-30 flex shrink-0 items-center justify-between gap-2 border-b border-border bg-surface/95 px-3 py-2 backdrop-blur-md lg:hidden"
			>
				<div class="flex min-w-0 flex-1 items-center gap-2.5">
					<a href="/" class="shrink-0" aria-label="Ir al inicio">
						<img src="/icons/icon.svg" alt="" class="h-8 w-8 rounded-lg" />
					</a>
					{#if session.projects.length > 0}
						<div class="relative min-w-0 flex-1 max-w-[240px]">
							<label for="mobile-project-select" class="visually-hidden">Proyecto activo</label>
							<select
								id="mobile-project-select"
								value={session.activeProjectId ?? ''}
								onchange={handleProjectSelect}
								class="h-9 w-full appearance-none truncate rounded-lg border border-border bg-canvas pr-7 pl-2.5 text-xs font-semibold text-ink"
							>
								{#each session.projects as project (project.id)}
									<option value={project.id}>{project.name}</option>
								{/each}
							</select>
							<ChevronDown
								class="pointer-events-none absolute top-1/2 right-2 h-3.5 w-3.5 -translate-y-1/2 text-ink-subtle"
								aria-hidden="true"
							/>
						</div>
					{:else}
						<span class="font-display truncate text-sm font-bold text-ink">Territorio</span>
					{/if}
				</div>

				<button
					type="button"
					onclick={handleLogout}
					aria-label="Cerrar sesión"
					class="touch-target inline-flex items-center justify-center rounded-lg border border-border bg-canvas px-2.5 text-ink-muted transition hover:bg-surface-subtle hover:text-ink"
				>
					<LogOut class="h-4 w-4" aria-hidden="true" />
				</button>
			</header>

			<main
				id="contenido-principal"
				tabindex="-1"
				class={isMapRoute
					? 'relative min-h-0 flex-1 pb-[calc(62px+env(safe-area-inset-bottom,0px))] lg:pb-0'
					: 'mx-auto w-full max-w-5xl flex-1 px-4 pt-6 pb-24 sm:px-6 lg:px-8 lg:py-8'}
			>
				{@render children()}
			</main>

			<!-- Mobile bottom navigation -->
			<nav
				class="safe-bottom fixed inset-x-0 bottom-0 z-30 border-t border-border bg-surface/95 backdrop-blur-md lg:hidden"
				aria-label="Navegación inferior"
			>
				<ul class="mx-auto flex max-w-md items-stretch justify-around px-1">
					{#each navItems as item (item.href)}
						{@const active =
							item.href === '/'
								? page.url.pathname === '/'
								: page.url.pathname.startsWith(item.href)}
						{@const Icon = item.icon}
						<li class="flex-1">
							<a
								href={item.href}
								aria-current={active ? 'page' : undefined}
								class="touch-target flex flex-col items-center justify-center gap-0.5 py-2 text-[11px] font-medium transition {active
									? 'font-semibold text-brand'
									: 'text-ink-muted hover:text-ink'}"
							>
								<Icon class="h-5 w-5" aria-hidden="true" />
								<span>{item.label}</span>
							</a>
						</li>
					{/each}
				</ul>
			</nav>
		</div>
	</div>
{/if}
