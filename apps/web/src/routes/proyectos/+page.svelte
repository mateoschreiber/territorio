<script lang="ts">
	import { onMount } from 'svelte';
	import {
		Plus,
		Copy,
		Archive,
		Users,
		Pencil,
		Check,
		AlertCircle,
		CheckCircle2,
		UserPlus,
		Trash2,
		MapPin
	} from '@lucide/svelte';
	import { api, ApiClientError } from '$lib/api';
	import { session } from '$lib/session.svelte';
	import ModalDialog from '$lib/components/ModalDialog.svelte';
	import {
		DEFAULT_MAP_CENTER,
		DEFAULT_MAP_ZOOM,
		formatDate,
		modeLabel,
		roleLabel,
		statusBadgeClass,
		statusLabel
	} from '$lib/format';
	import type {
		ParticipationMode,
		ProjectDto,
		ProjectMemberDto,
		ProjectStatus,
		UserDto
	} from '$lib/types';

	let filterStatus = $state<ProjectStatus | ''>('');
	let projects = $state<ProjectDto[]>([]);
	let loading = $state(true);
	let errorMessage = $state('');
	let successMessage = $state('');
	let busy = $state(false);

	// Create modal
	let showCreateModal = $state(false);
	let createName = $state('');
	let createDescription = $state('');
	let createStatus = $state<ProjectStatus>('active');
	let createMode = $state<ParticipationMode>('both');
	let createCenterLon = $state(String(DEFAULT_MAP_CENTER[0]));
	let createCenterLat = $state(String(DEFAULT_MAP_CENTER[1]));

	// Edit modal
	let editingProject = $state<ProjectDto | null>(null);
	let editName = $state('');
	let editDescription = $state('');
	let editStatus = $state<ProjectStatus>('draft');
	let editMode = $state<ParticipationMode>('both');
	let editCenterLon = $state(String(DEFAULT_MAP_CENTER[0]));
	let editCenterLat = $state(String(DEFAULT_MAP_CENTER[1]));

	// Clone modal
	let cloningProject = $state<ProjectDto | null>(null);
	let cloneName = $state('');

	// Members modal
	let membersProject = $state<ProjectDto | null>(null);
	let members = $state<ProjectMemberDto[]>([]);
	let allUsers = $state<UserDto[]>([]);
	let selectedUserId = $state('');
	let loadingMembers = $state(false);

	let confirmArchiveId = $state<string | null>(null);
	let confirmRemoveMemberId = $state<string | null>(null);
	let loadSeq = 0;

	onMount(() => {
		if (filterStatus === '' && session.projects.length > 0) {
			projects = session.projects;
			loading = false;
		} else {
			loadProjects();
		}
	});

	async function loadProjects() {
		const seq = ++loadSeq;
		loading = true;
		errorMessage = '';
		try {
			if (filterStatus === '') {
				await session.loadProjects();
				if (seq !== loadSeq) return;
				if (session.loadError) {
					errorMessage = session.loadError;
				} else {
					projects = session.projects;
				}
			} else {
				const res = await api.projects.list(filterStatus);
				if (seq !== loadSeq) return;
				projects = res.projects;
			}
		} catch (err) {
			if (seq !== loadSeq) return;
			errorMessage = err instanceof ApiClientError ? err.message : 'Error cargando proyectos.';
		} finally {
			if (seq === loadSeq) loading = false;
		}
	}

	function setFilter(status: ProjectStatus | '') {
		filterStatus = status;
		loadProjects();
	}

	function clearFeedback() {
		errorMessage = '';
		successMessage = '';
	}

	function parseMapConfig(
		lonStr: string,
		latStr: string,
		fallbackZoom: number = DEFAULT_MAP_ZOOM
	): { center: [number, number]; zoom: number } | null {
		const lon = Number(lonStr.trim().replace(',', '.'));
		const lat = Number(latStr.trim().replace(',', '.'));
		if (
			!Number.isFinite(lon) ||
			!Number.isFinite(lat) ||
			lon < -180 ||
			lon > 180 ||
			lat < -90 ||
			lat > 90
		) {
			return null;
		}
		return { center: [lon, lat], zoom: fallbackZoom };
	}

	async function handleCreate(event: SubmitEvent) {
		event.preventDefault();
		clearFeedback();
		const mapCfg = parseMapConfig(createCenterLon, createCenterLat);
		if (!mapCfg) {
			errorMessage =
				'Las coordenadas iniciales del mapa deben ser válidas (latitud -90..90, longitud -180..180).';
			return;
		}
		busy = true;
		try {
			const created = await api.projects.create({
				name: createName,
				description: createDescription,
				status: createStatus,
				config: {
					participation_mode: createMode,
					allow_anonymous: true,
					map: mapCfg
				}
			});
			createName = '';
			createDescription = '';
			createStatus = 'active';
			createMode = 'both';
			createCenterLon = String(DEFAULT_MAP_CENTER[0]);
			createCenterLat = String(DEFAULT_MAP_CENTER[1]);
			showCreateModal = false;
			successMessage = `Proyecto «${created.name}» creado correctamente.`;
			await loadProjects();
			session.selectProject(created.id);
		} catch (err) {
			errorMessage = err instanceof ApiClientError ? err.message : 'No se pudo crear el proyecto.';
		} finally {
			busy = false;
		}
	}

	function openEdit(project: ProjectDto) {
		clearFeedback();
		editingProject = project;
		editName = project.name;
		editDescription = project.description;
		editStatus = project.status;
		editMode = project.config?.participation_mode ?? 'both';
		const c = project.config?.map?.center ?? DEFAULT_MAP_CENTER;
		editCenterLon = String(c[0]);
		editCenterLat = String(c[1]);
	}

	async function handleUpdate(event: SubmitEvent) {
		event.preventDefault();
		if (!editingProject) return;
		clearFeedback();
		const mapCfg = parseMapConfig(
			editCenterLon,
			editCenterLat,
			editingProject.config?.map?.zoom ?? DEFAULT_MAP_ZOOM
		);
		if (!mapCfg) {
			errorMessage =
				'Las coordenadas iniciales del mapa deben ser válidas (latitud -90..90, longitud -180..180).';
			return;
		}
		busy = true;
		try {
			const updated = await api.projects.update(editingProject.id, {
				name: editName,
				description: editDescription,
				status: editStatus,
				config: {
					...editingProject.config,
					participation_mode: editMode,
					map: {
						...editingProject.config?.map,
						...mapCfg
					}
				}
			});
			editingProject = null;
			successMessage = `Proyecto «${updated.name}» actualizado.`;
			await loadProjects();
		} catch (err) {
			errorMessage = err instanceof ApiClientError ? err.message : 'No se pudo actualizar.';
		} finally {
			busy = false;
		}
	}

	function openClone(project: ProjectDto) {
		clearFeedback();
		cloningProject = project;
		cloneName = `${project.name} (copia)`;
	}

	async function handleClone(event: SubmitEvent) {
		event.preventDefault();
		if (!cloningProject) return;
		clearFeedback();
		busy = true;
		try {
			const cloned = await api.projects.clone(cloningProject.id, cloneName.trim() || undefined);
			cloningProject = null;
			cloneName = '';
			successMessage = `Configuración duplicada en «${cloned.name}».`;
			await loadProjects();
		} catch (err) {
			errorMessage = err instanceof ApiClientError ? err.message : 'No se pudo duplicar.';
		} finally {
			busy = false;
		}
	}

	async function handleArchive(project: ProjectDto) {
		clearFeedback();
		busy = true;
		try {
			const archived = await api.projects.archive(project.id);
			confirmArchiveId = null;
			successMessage = `Proyecto «${archived.name}» archivado.`;
			await loadProjects();
		} catch (err) {
			errorMessage = err instanceof ApiClientError ? err.message : 'No se pudo archivar.';
		} finally {
			busy = false;
		}
	}

	async function openMembers(project: ProjectDto) {
		clearFeedback();
		membersProject = project;
		loadingMembers = true;
		selectedUserId = '';
		try {
			const [memRes, usersRes] = await Promise.all([
				api.projects.members.list(project.id),
				api.users.list()
			]);
			members = memRes.members;
			allUsers = usersRes.users;
		} catch (err) {
			errorMessage = err instanceof ApiClientError ? err.message : 'Error cargando membresías.';
		} finally {
			loadingMembers = false;
		}
	}

	const availableUsersToAdd = $derived(
		allUsers.filter((u) => u.active && !members.some((m) => m.user_id === u.id))
	);

	async function handleAddMember(event: SubmitEvent) {
		event.preventDefault();
		if (!membersProject || !selectedUserId) return;
		clearFeedback();
		busy = true;
		try {
			const res = await api.projects.members.add(membersProject.id, selectedUserId);
			members = res.members;
			selectedUserId = '';
			successMessage = 'Miembro asignado al proyecto.';
			await loadProjects();
		} catch (err) {
			errorMessage = err instanceof ApiClientError ? err.message : 'No se pudo asignar miembro.';
		} finally {
			busy = false;
		}
	}

	async function handleRemoveMember(userId: string) {
		if (!membersProject) return;
		clearFeedback();
		busy = true;
		try {
			const res = await api.projects.members.remove(membersProject.id, userId);
			members = res.members;
			confirmRemoveMemberId = null;
			successMessage = 'Acceso revocado.';
			await loadProjects();
		} catch (err) {
			errorMessage = err instanceof ApiClientError ? err.message : 'No se pudo quitar el acceso.';
		} finally {
			busy = false;
		}
	}
</script>

<svelte:head>
	<title>Proyectos · Territorio</title>
</svelte:head>

<div class="space-y-6">
	<header class="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
		<div>
			<h1 class="font-display text-2xl font-bold tracking-tight text-ink">Proyectos</h1>
			<p class="mt-0.5 text-sm text-ink-muted">
				{#if session.isAdmin}
					Organiza espacios de trabajo independientes, equipos y ubicación inicial.
				{:else}
					Proyectos asignados a tu cuenta.
				{/if}
			</p>
		</div>

		{#if session.isAdmin}
			<button
				type="button"
				onclick={() => {
					clearFeedback();
					showCreateModal = true;
				}}
				class="touch-target inline-flex items-center justify-center gap-2 rounded-xl bg-brand px-4 text-sm font-semibold text-white shadow-(--shadow-xs) transition hover:bg-brand-hover"
			>
				<Plus class="h-4 w-4" aria-hidden="true" />
				<span>Nuevo proyecto</span>
			</button>
		{/if}
	</header>

	{#if errorMessage}
		<div
			role="alert"
			class="flex items-start gap-2.5 rounded-xl border border-danger-border bg-danger-soft px-4 py-3 text-sm text-danger"
		>
			<AlertCircle class="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" />
			<span>{errorMessage}</span>
		</div>
	{/if}

	{#if successMessage}
		<div
			role="status"
			aria-live="polite"
			class="flex items-start gap-2.5 rounded-xl border border-brand-border bg-brand-soft px-4 py-3 text-sm text-brand"
		>
			<CheckCircle2 class="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" />
			<span>{successMessage}</span>
		</div>
	{/if}

	<!-- Status filter pills -->
	<div class="flex flex-wrap gap-2" role="group" aria-label="Filtrar por estado">
		{#each [
			{ value: '', label: 'Todos' },
			{ value: 'active', label: 'Activos' },
			{ value: 'draft', label: 'Borradores' },
			{ value: 'archived', label: 'Archivados' }
		] as tab (tab.value)}
			<button
				type="button"
				onclick={() => setFilter(tab.value as ProjectStatus | '')}
				class="touch-target rounded-full border px-4 text-xs font-semibold transition {filterStatus ===
				tab.value
					? 'border-ink bg-ink text-white'
					: 'border-border bg-surface text-ink-muted hover:border-border-strong hover:text-ink'}"
			>
				{tab.label}
			</button>
		{/each}
	</div>

	<!-- Projects list -->
	{#if loading}
		<div class="rounded-2xl border border-border bg-surface p-8 text-center text-sm text-ink-muted">
			Cargando proyectos…
		</div>
	{:else if projects.length === 0}
		<div class="rounded-2xl border border-dashed border-border bg-surface p-10 text-center">
			<p class="text-sm font-semibold text-ink">No hay proyectos para este filtro</p>
			<p class="mt-1 text-xs text-ink-muted">
				{#if session.isAdmin}
					Crea un nuevo proyecto para comenzar.
				{:else}
					Solicita asignación a un administrador si esperabas ver un proyecto.
				{/if}
			</p>
		</div>
	{:else}
		<div class="grid gap-4 md:grid-cols-2">
			{#each projects as project (project.id)}
				{@const isSelected = session.activeProjectId === project.id}
				<article
					class="flex flex-col justify-between rounded-2xl border bg-surface p-5 shadow-(--shadow-xs) transition {isSelected
						? 'border-brand ring-1 ring-brand/25'
						: 'border-border'}"
				>
					<div>
						<div class="flex items-start justify-between gap-2">
							<div class="min-w-0">
								<div class="flex flex-wrap items-center gap-2">
									<span
										class="inline-flex items-center rounded-full border px-2.5 py-0.5 text-[11px] font-semibold {statusBadgeClass(
											project.status
										)}"
									>
										{statusLabel(project.status)}
									</span>
									{#if isSelected}
										<span class="text-[11px] font-semibold text-brand">En uso</span>
									{/if}
								</div>
								<h2 class="font-display mt-2 text-lg font-bold text-ink">{project.name}</h2>
							</div>
						</div>

						{#if project.description}
							<p class="mt-1.5 line-clamp-2 text-sm text-ink-muted">{project.description}</p>
						{/if}

						<dl class="mt-4 flex flex-wrap gap-x-5 gap-y-1.5 text-xs text-ink-muted">
							<div>
								<dt class="inline font-medium text-ink">Modalidad:</dt>
								<dd class="ml-1 inline">{modeLabel(project.config?.participation_mode)}</dd>
							</div>
							<div>
								<dt class="inline font-medium text-ink">Equipo:</dt>
								<dd class="tabular-nums ml-1 inline">{project.member_count}</dd>
							</div>
							<div>
								<dt class="inline font-medium text-ink">Creado:</dt>
								<dd class="ml-1 inline">{formatDate(project.created_at)}</dd>
							</div>
						</dl>
					</div>

					<div class="mt-5 flex flex-wrap items-center gap-2 border-t border-border pt-4">
						<button
							type="button"
							onclick={() => session.selectProject(project.id)}
							class="touch-target inline-flex items-center gap-1.5 rounded-xl px-3.5 text-xs font-semibold transition {isSelected
								? 'bg-brand-soft text-brand'
								: 'bg-brand text-white hover:bg-brand-hover'}"
						>
							<Check class="h-3.5 w-3.5" aria-hidden="true" />
							<span>{isSelected ? 'Activo' : 'Seleccionar'}</span>
						</button>

						{#if session.isAdmin}
							<button
								type="button"
								onclick={() => openEdit(project)}
								class="touch-target inline-flex items-center gap-1.5 rounded-xl border border-border bg-canvas px-3 text-xs font-medium text-ink transition hover:bg-surface-subtle"
							>
								<Pencil class="h-3.5 w-3.5" aria-hidden="true" />
								<span>Editar</span>
							</button>

							<button
								type="button"
								onclick={() => openMembers(project)}
								class="touch-target inline-flex items-center gap-1.5 rounded-xl border border-border bg-canvas px-3 text-xs font-medium text-ink transition hover:bg-surface-subtle"
							>
								<Users class="h-3.5 w-3.5" aria-hidden="true" />
								<span>Equipo</span>
							</button>

							<button
								type="button"
								onclick={() => openClone(project)}
								class="touch-target inline-flex items-center gap-1.5 rounded-xl border border-border bg-canvas px-3 text-xs font-medium text-ink transition hover:bg-surface-subtle"
							>
								<Copy class="h-3.5 w-3.5" aria-hidden="true" />
								<span>Duplicar</span>
							</button>

							{#if project.status !== 'archived'}
								{#if confirmArchiveId === project.id}
									<div class="flex items-center gap-1.5">
										<button
											type="button"
											disabled={busy}
											onclick={() => handleArchive(project)}
											class="touch-target rounded-xl bg-danger px-3 text-xs font-semibold text-white hover:bg-danger-hover disabled:opacity-60"
										>
											Confirmar archivo
										</button>
										<button
											type="button"
											onclick={() => (confirmArchiveId = null)}
											class="touch-target rounded-xl border border-border bg-canvas px-2.5 text-xs text-ink-muted"
										>
											Cancelar
										</button>
									</div>
								{:else}
									<button
										type="button"
										onclick={() => (confirmArchiveId = project.id)}
										class="touch-target inline-flex items-center gap-1.5 rounded-xl border border-border bg-canvas px-3 text-xs font-medium text-ink-muted transition hover:bg-surface-subtle hover:text-ink"
									>
										<Archive class="h-3.5 w-3.5" aria-hidden="true" />
										<span>Archivar</span>
									</button>
								{/if}
							{/if}
						{/if}
					</div>
				</article>
			{/each}
		</div>
	{/if}
</div>

<!-- Create Project Modal -->
<ModalDialog bind:open={showCreateModal} title="Nuevo proyecto" size="md">
	<form onsubmit={handleCreate} class="space-y-4">
		<div>
			<label for="create-name" class="mb-1.5 block text-sm font-medium text-ink">Nombre</label>
			<input
				id="create-name"
				type="text"
				bind:value={createName}
				required
				minlength="2"
				maxlength="160"
				placeholder="Ej. Barrio Centro — Encarnación"
				class="touch-target w-full rounded-xl border border-border bg-canvas px-3.5 text-sm text-ink focus:border-brand focus:bg-surface"
			/>
		</div>

		<div class="grid gap-3 sm:grid-cols-2">
			<div>
				<label for="create-status" class="mb-1.5 block text-sm font-medium text-ink">Estado</label>
				<select
					id="create-status"
					bind:value={createStatus}
					class="touch-target w-full rounded-xl border border-border bg-canvas px-3 text-sm text-ink"
				>
					<option value="active">Activo</option>
					<option value="draft">Borrador</option>
				</select>
			</div>
			<div>
				<label for="create-mode" class="mb-1.5 block text-sm font-medium text-ink">Modalidad</label>
				<select
					id="create-mode"
					bind:value={createMode}
					class="touch-target w-full rounded-xl border border-border bg-canvas px-3 text-sm text-ink"
				>
					<option value="both">Encuesta y mapa</option>
					<option value="survey_only">Solo encuesta</option>
					<option value="map_only">Solo mapa</option>
				</select>
			</div>
		</div>

		<div>
			<label for="create-desc" class="mb-1.5 block text-sm font-medium text-ink">Descripción</label>
			<textarea
				id="create-desc"
				rows="3"
				bind:value={createDescription}
				maxlength="2000"
				placeholder="Objetivo territorial y zona de trabajo…"
				class="w-full rounded-xl border border-border bg-canvas p-3 text-sm text-ink focus:border-brand focus:bg-surface"
			></textarea>
		</div>

		<div class="rounded-xl border border-border bg-canvas p-3.5">
			<div class="mb-2 flex items-center justify-between gap-2">
				<span class="inline-flex items-center gap-1.5 text-xs font-semibold text-ink">
					<MapPin class="h-3.5 w-3.5 text-brand" aria-hidden="true" />
					<span>Centro inicial del mapa</span>
				</span>
				<button
					type="button"
					onclick={() => {
						createCenterLon = String(DEFAULT_MAP_CENTER[0]);
						createCenterLat = String(DEFAULT_MAP_CENTER[1]);
					}}
					class="text-[11px] font-semibold text-brand hover:underline"
				>
					Usar Encarnación
				</button>
			</div>
			<div class="grid grid-cols-2 gap-2">
				<div>
					<label for="create-lat" class="mb-1 block text-[11px] text-ink-muted">Latitud</label>
					<input
						id="create-lat"
						type="text"
						bind:value={createCenterLat}
						class="tabular-nums h-10 w-full rounded-lg border border-border bg-surface px-2.5 text-xs text-ink"
					/>
				</div>
				<div>
					<label for="create-lon" class="mb-1 block text-[11px] text-ink-muted">Longitud</label>
					<input
						id="create-lon"
						type="text"
						bind:value={createCenterLon}
						class="tabular-nums h-10 w-full rounded-lg border border-border bg-surface px-2.5 text-xs text-ink"
					/>
				</div>
			</div>
		</div>

		<div class="flex justify-end gap-2 pt-2">
			<button
				type="button"
				onclick={() => (showCreateModal = false)}
				class="touch-target rounded-xl border border-border bg-canvas px-4 text-sm font-medium text-ink"
			>
				Cancelar
			</button>
			<button
				type="submit"
				disabled={busy}
				class="touch-target rounded-xl bg-brand px-5 text-sm font-semibold text-white hover:bg-brand-hover disabled:opacity-60"
			>
				{busy ? 'Creando…' : 'Crear proyecto'}
			</button>
		</div>
	</form>
</ModalDialog>

<!-- Edit Project Modal -->
<ModalDialog
	open={editingProject !== null}
	title="Editar proyecto"
	subtitle={editingProject?.name ?? ''}
	onclose={() => (editingProject = null)}
>
	<form onsubmit={handleUpdate} class="space-y-4">
		<div>
			<label for="edit-name" class="mb-1.5 block text-sm font-medium text-ink">Nombre</label>
			<input
				id="edit-name"
				type="text"
				bind:value={editName}
				required
				minlength="2"
				maxlength="160"
				class="touch-target w-full rounded-xl border border-border bg-canvas px-3.5 text-sm text-ink focus:border-brand focus:bg-surface"
			/>
		</div>

		<div class="grid gap-3 sm:grid-cols-2">
			<div>
				<label for="edit-status" class="mb-1.5 block text-sm font-medium text-ink">Estado</label>
				<select
					id="edit-status"
					bind:value={editStatus}
					class="touch-target w-full rounded-xl border border-border bg-canvas px-3 text-sm text-ink"
				>
					<option value="draft">Borrador</option>
					<option value="active">Activo</option>
					<option value="archived">Archivado</option>
				</select>
			</div>
			<div>
				<label for="edit-mode" class="mb-1.5 block text-sm font-medium text-ink">Modalidad</label>
				<select
					id="edit-mode"
					bind:value={editMode}
					class="touch-target w-full rounded-xl border border-border bg-canvas px-3 text-sm text-ink"
				>
					<option value="both">Encuesta y mapa</option>
					<option value="survey_only">Solo encuesta</option>
					<option value="map_only">Solo mapa</option>
				</select>
			</div>
		</div>

		<div>
			<label for="edit-desc" class="mb-1.5 block text-sm font-medium text-ink">Descripción</label>
			<textarea
				id="edit-desc"
				rows="3"
				bind:value={editDescription}
				maxlength="2000"
				class="w-full rounded-xl border border-border bg-canvas p-3 text-sm text-ink focus:border-brand focus:bg-surface"
			></textarea>
		</div>

		<div class="rounded-xl border border-border bg-canvas p-3.5">
			<div class="mb-2 flex items-center justify-between gap-2">
				<span class="inline-flex items-center gap-1.5 text-xs font-semibold text-ink">
					<MapPin class="h-3.5 w-3.5 text-brand" aria-hidden="true" />
					<span>Centro inicial del mapa</span>
				</span>
				<button
					type="button"
					onclick={() => {
						editCenterLon = String(DEFAULT_MAP_CENTER[0]);
						editCenterLat = String(DEFAULT_MAP_CENTER[1]);
					}}
					class="text-[11px] font-semibold text-brand hover:underline"
				>
					Usar Encarnación
				</button>
			</div>
			<div class="grid grid-cols-2 gap-2">
				<div>
					<label for="edit-lat" class="mb-1 block text-[11px] text-ink-muted">Latitud</label>
					<input
						id="edit-lat"
						type="text"
						bind:value={editCenterLat}
						class="tabular-nums h-10 w-full rounded-lg border border-border bg-surface px-2.5 text-xs text-ink"
					/>
				</div>
				<div>
					<label for="edit-lon" class="mb-1 block text-[11px] text-ink-muted">Longitud</label>
					<input
						id="edit-lon"
						type="text"
						bind:value={editCenterLon}
						class="tabular-nums h-10 w-full rounded-lg border border-border bg-surface px-2.5 text-xs text-ink"
					/>
				</div>
			</div>
		</div>

		<div class="flex justify-end gap-2 pt-2">
			<button
				type="button"
				onclick={() => (editingProject = null)}
				class="touch-target rounded-xl border border-border bg-canvas px-4 text-sm font-medium text-ink"
			>
				Cancelar
			</button>
			<button
				type="submit"
				disabled={busy}
				class="touch-target rounded-xl bg-brand px-5 text-sm font-semibold text-white hover:bg-brand-hover disabled:opacity-60"
			>
				{busy ? 'Guardando…' : 'Guardar cambios'}
			</button>
		</div>
	</form>
</ModalDialog>

<!-- Clone Project Modal -->
<ModalDialog
	open={cloningProject !== null}
	title="Duplicar configuración"
	subtitle="Copia parámetros del proyecto sin incluir respuestas, fotos ni historial."
	size="sm"
	onclose={() => (cloningProject = null)}
>
	<form onsubmit={handleClone} class="space-y-4">
		<div>
			<label for="clone-name" class="mb-1.5 block text-sm font-medium text-ink">
				Nombre del nuevo proyecto
			</label>
			<input
				id="clone-name"
				type="text"
				bind:value={cloneName}
				required
				minlength="2"
				maxlength="160"
				class="touch-target w-full rounded-xl border border-border bg-canvas px-3.5 text-sm text-ink focus:border-brand focus:bg-surface"
			/>
		</div>
		<div class="flex justify-end gap-2 pt-2">
			<button
				type="button"
				onclick={() => (cloningProject = null)}
				class="touch-target rounded-xl border border-border bg-canvas px-4 text-sm font-medium text-ink"
			>
				Cancelar
			</button>
			<button
				type="submit"
				disabled={busy}
				class="touch-target rounded-xl bg-brand px-5 text-sm font-semibold text-white hover:bg-brand-hover disabled:opacity-60"
			>
				{busy ? 'Duplicando…' : 'Crear copia'}
			</button>
		</div>
	</form>
</ModalDialog>

<!-- Members Modal -->
<ModalDialog
	open={membersProject !== null}
	title="Equipo del proyecto"
	subtitle={membersProject?.name ?? ''}
	onclose={() => (membersProject = null)}
>
	{#if loadingMembers}
		<p class="py-6 text-center text-sm text-ink-muted">Cargando integrantes…</p>
	{:else}
		<div class="space-y-4">
			<form onsubmit={handleAddMember} class="flex flex-col gap-2 sm:flex-row">
				<label for="add-member-select" class="visually-hidden">Seleccionar integrante</label>
				<select
					id="add-member-select"
					bind:value={selectedUserId}
					class="touch-target flex-1 rounded-xl border border-border bg-canvas px-3 text-sm text-ink"
				>
					<option value="">Selecciona una cuenta activa…</option>
					{#each availableUsersToAdd as user (user.id)}
						<option value={user.id}>
							{user.display_name} (@{user.login} · {roleLabel(user.role)})
						</option>
					{/each}
				</select>
				<button
					type="submit"
					disabled={busy || !selectedUserId}
					class="touch-target inline-flex items-center justify-center gap-1.5 rounded-xl bg-brand px-4 text-sm font-semibold text-white hover:bg-brand-hover disabled:opacity-50"
				>
					<UserPlus class="h-4 w-4" aria-hidden="true" />
					<span>Asignar</span>
				</button>
			</form>

			{#if members.length === 0}
				<p class="rounded-xl border border-dashed border-border bg-canvas p-5 text-center text-xs text-ink-muted">
					Sin facilitadores asignados todavía.
				</p>
			{:else}
				<ul class="divide-y divide-border rounded-xl border border-border bg-surface">
					{#each members as member (member.user_id)}
						<li class="flex items-center justify-between gap-3 px-3.5 py-2.5">
							<div class="min-w-0">
								<p class="truncate text-sm font-semibold text-ink">
									{member.display_name} {!member.active ? '(inactivo)' : ''}
								</p>
								<p class="text-xs text-ink-muted">
									@{member.login} · {roleLabel(member.role)}
								</p>
							</div>
							{#if confirmRemoveMemberId === member.user_id}
								<div class="flex items-center gap-1.5">
									<button
										type="button"
										disabled={busy}
										onclick={() => handleRemoveMember(member.user_id)}
										class="rounded-lg bg-danger px-2.5 py-1 text-xs font-semibold text-white"
									>
										Confirmar
									</button>
									<button
										type="button"
										onclick={() => (confirmRemoveMemberId = null)}
										class="rounded-lg border border-border px-2 py-1 text-xs text-ink-muted"
									>
										Cancelar
									</button>
								</div>
							{:else}
								<button
									type="button"
									onclick={() => (confirmRemoveMemberId = member.user_id)}
									aria-label="Quitar acceso a {member.display_name}"
									class="inline-flex h-8 w-8 items-center justify-center rounded-lg text-ink-muted hover:bg-danger-soft hover:text-danger"
								>
									<Trash2 class="h-4 w-4" aria-hidden="true" />
								</button>
							{/if}
						</li>
					{/each}
				</ul>
			{/if}
		</div>
	{/if}
</ModalDialog>
