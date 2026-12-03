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
		BarChart3,
		ChevronDown
	} from '@lucide/svelte';
	import { session } from '$lib/session.svelte';
	import { roleLabel } from '$lib/format';

	let { children } = $props();

	onMount(async () => {
		if ('serviceWorker' in navigator) {
			navigator.serviceWorker.register('/sw.js').catch(() => {});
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
	const navItems = $derived([
		{ href: '/', label: 'Inicio', icon: Compass },
		{ href: '/encuestas', label: 'Encuestas', icon: ClipboardList },
		{ href: '/proyectos', label: 'Proyectos', icon: FolderKanban },
		...(session.isAdmin ? [{ href: '/cuentas', label: 'Cuentas', icon: Users }] : [])
	]);

	const futureItems = [
		{ label: 'Mapa y fotos', phase: 'F3', icon: MapPin },
		{ label: 'Análisis y GIS', phase: 'F5', icon: BarChart3 }
	];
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
		class="sr-only focus:not-sr-only focus:fixed focus:top-3 focus:left-3 focus:z-50 focus:rounded-lg focus:bg-brand focus:px-4 focus:py-2 focus:text-sm focus:font-medium focus:text-white"
	>
		Saltar al contenido principal
	</a>

	<div class="flex min-h-dvh bg-canvas text-ink">
		<!-- Desktop Sidebar -->
		<aside
			class="hidden w-64 shrink-0 flex-col border-r border-border bg-surface lg:flex"
			aria-label="Navegación principal"
		>
			<div class="border-b border-border px-5 py-5">
				<a href="/" class="flex items-center gap-3">
					<img src="/icons/icon.svg" alt="" class="h-9 w-9 rounded-lg" />
					<div class="min-w-0">
						<span class="block text-base font-semibold tracking-tight text-ink">Territorio</span>
						<span class="block text-xs text-ink-muted">Fase 2 · Encuestas</span>
					</div>
				</a>
			</div>

			<div class="border-b border-border px-4 py-4">
				<label
					for="desktop-project-select"
					class="mb-1.5 block text-xs font-medium tracking-wide text-ink-muted uppercase"
				>
					Proyecto activo
				</label>
				<div class="relative">
					<select
						id="desktop-project-select"
						value={session.activeProjectId ?? ''}
						onchange={handleProjectSelect}
						disabled={session.projects.length === 0}
						class="touch-target w-full appearance-none rounded-lg border border-border bg-canvas pr-9 pl-3 text-sm font-medium text-ink transition hover:border-border-strong disabled:opacity-60"
					>
						{#if session.projects.length === 0}
							<option value="">Sin proyectos asignados</option>
						{:else}
							{#each session.projects as project (project.id)}
								<option value={project.id}>{project.name}</option>
							{/each}
						{/if}
					</select>
					<ChevronDown
						class="pointer-events-none absolute top-1/2 right-3 h-4 w-4 -translate-y-1/2 text-ink-muted"
						aria-hidden="true"
					/>
				</div>
			</div>

			<nav class="flex-1 space-y-6 overflow-y-auto px-3 py-4" aria-label="Secciones disponibles">
				<ul class="space-y-1">
					{#each navItems as item (item.href)}
						{@const active = page.url.pathname === item.href}
						{@const Icon = item.icon}
						<li>
							<a
								href={item.href}
								aria-current={active ? 'page' : undefined}
								class="touch-target flex items-center gap-3 rounded-lg px-3 text-sm font-medium transition {active
									? 'bg-brand-soft text-brand ring-1 ring-brand-border'
									: 'text-ink-muted hover:bg-surface-subtle hover:text-ink'}"
							>
								<Icon class="h-4 w-4 shrink-0" aria-hidden="true" />
								<span>{item.label}</span>
							</a>
						</li>
					{/each}
				</ul>

				<div>
					<p class="mb-2 px-3 text-xs font-medium tracking-wide text-ink-subtle uppercase">
						Módulos pendientes
					</p>
					<ul class="space-y-1">
						{#each futureItems as item (item.label)}
							{@const Icon = item.icon}
							<li>
								<span
									class="flex min-h-10 items-center justify-between rounded-lg px-3 text-sm text-ink-subtle/80"
									aria-disabled="true"
								>
									<span class="flex items-center gap-3">
										<Icon class="h-4 w-4 shrink-0" aria-hidden="true" />
										<span>{item.label}</span>
									</span>
									<span
										class="rounded border border-border bg-canvas px-1.5 py-0.5 text-[11px] font-medium"
									>
										{item.phase}
									</span>
								</span>
							</li>
						{/each}
					</ul>
				</div>
			</nav>

			<div class="border-t border-border p-4">
				<div class="mb-3 min-w-0">
					<p class="truncate text-sm font-semibold text-ink">{session.user.display_name}</p>
					<p class="truncate text-xs text-ink-muted">
						@{session.user.login} · {roleLabel(session.user.role)}
					</p>
				</div>
				<button
					type="button"
					onclick={handleLogout}
					class="touch-target flex w-full items-center justify-center gap-2 rounded-lg border border-border bg-canvas px-3 text-sm font-medium text-ink transition hover:bg-surface-subtle"
				>
					<LogOut class="h-4 w-4" aria-hidden="true" />
					<span>Cerrar sesión</span>
				</button>
			</div>
		</aside>

		<!-- Main content area -->
		<div class="flex min-w-0 flex-1 flex-col">
			<!-- Mobile top header -->
			<header
				class="safe-top sticky top-0 z-30 flex items-center justify-between gap-2 border-b border-border bg-surface/95 px-3 py-2 backdrop-blur lg:hidden"
			>
				<a href="/" class="flex min-w-0 items-center gap-2">
					<img src="/icons/icon.svg" alt="" class="h-8 w-8 shrink-0 rounded-lg" />
					<div class="min-w-0">
						<span class="block truncate text-sm font-semibold leading-tight text-ink">
							Territorio
						</span>
						<span class="block truncate text-[11px] text-ink-muted">
							{session.activeProject?.name ?? 'Sin proyecto activo'}
						</span>
					</div>
				</a>

				<button
					type="button"
					onclick={handleLogout}
					aria-label="Cerrar sesión"
					title="Cerrar sesión"
					class="touch-target inline-flex items-center justify-center rounded-lg border border-border bg-canvas px-2.5 text-ink-muted transition hover:bg-surface-subtle hover:text-ink"
				>
					<LogOut class="h-4 w-4" aria-hidden="true" />
				</button>
			</header>

			<main
				id="contenido-principal"
				class="mx-auto w-full max-w-5xl flex-1 px-3 pt-5 pb-24 sm:px-6 lg:px-8 lg:py-8"
			>
				{@render children()}
			</main>

			<!-- Mobile bottom navigation -->
			<nav
				class="safe-bottom fixed inset-x-0 bottom-0 z-30 border-t border-border bg-surface/95 backdrop-blur lg:hidden"
				aria-label="Navegación inferior"
			>
				<ul class="mx-auto flex max-w-md items-stretch justify-around px-1">
					{#each navItems as item (item.href)}
						{@const active = page.url.pathname === item.href}
						{@const Icon = item.icon}
						<li class="flex-1">
							<a
								href={item.href}
								aria-current={active ? 'page' : undefined}
								class="touch-target flex flex-col items-center justify-center gap-0.5 py-2 text-xs font-medium transition {active
									? 'text-brand'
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
