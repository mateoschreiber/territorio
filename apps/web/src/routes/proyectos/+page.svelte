<script lang="ts">
	import { onMount } from 'svelte';
	import {
		Plus,
		Copy,
		Archive,
		Users,
		Pencil,
		Check,
		X,
		AlertCircle,
		CheckCircle2,
		UserPlus,
		Trash2
	} from '@lucide/svelte';
	import { api, ApiClientError } from '$lib/api';
	import { session } from '$lib/session.svelte';
	import { formatDate, modeLabel, roleLabel, statusBadgeClass, statusLabel } from '$lib/format';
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

	// Admin panels state
	let showCreateForm = $state(false);
	let createName = $state('');
	let createDescription = $state('');
	let createStatus = $state<ProjectStatus>('active');
	let createMode = $state<ParticipationMode>('both');
	let busy = $state(false);

	let editingProject = $state<ProjectDto | null>(null);
	let editName = $state('');
	let editDescription = $state('');
	let editStatus = $state<ProjectStatus>('draft');
	let editMode = $state<ParticipationMode>('both');

	let cloningProject = $state<ProjectDto | null>(null);
	let cloneName = $state('');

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

	async function handleCreate(event: SubmitEvent) {
		event.preventDefault();
		clearFeedback();
		busy = true;
		try {
			const created = await api.projects.create({
				name: createName,
				description: createDescription,
				status: createStatus,
				config: { participation_mode: createMode, allow_anonymous: true }
			});
			createName = '';
			createDescription = '';
			createStatus = 'active';
			createMode = 'both';
			showCreateForm = false;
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
		cloningProject = null;
		membersProject = null;
		editName = project.name;
		editDescription = project.description;
		editStatus = project.status;
		editMode = project.config?.participation_mode ?? 'both';
	}

	async function handleUpdate(event: SubmitEvent) {
		event.preventDefault();
		if (!editingProject) return;
		clearFeedback();
		busy = true;
		try {
			const updated = await api.projects.update(editingProject.id, {
				name: editName,
				description: editDescription,
				status: editStatus,
				config: { ...editingProject.config, participation_mode: editMode }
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
		editingProject = null;
		membersProject = null;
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
			successMessage = `Configuración duplicada en «${cloned.name}» (borrador sin miembros ni datos).`;
			await loadProjects();
		} catch (err) {
			errorMessage = err instanceof ApiClientError ? err.message : 'No se pudo clonar el proyecto.';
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
			successMessage = `Proyecto «${archived.name}» archivado. Se conservan todos sus registros.`;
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
		editingProject = null;
		cloningProject = null;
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
			successMessage = 'Acceso al proyecto revocado para esta cuenta.';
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

<div class="space-y-5">
	<header class="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
		<div>
			<h1 class="text-2xl font-semibold tracking-tight text-ink">Proyectos</h1>
			<p class="mt-0.5 text-sm text-ink-muted">
				{#if session.isAdmin}
					Crea, configura, asigna facilitadores, clona o archiva proyectos independientes.
				{:else}
					Proyectos asignados a tu cuenta. Elige uno como proyecto activo de trabajo.
				{/if}
			</p>
		</div>

		{#if session.isAdmin}
			<button
				type="button"
				onclick={() => {
					clearFeedback();
					showCreateForm = !showCreateForm;
				}}
				class="touch-target inline-flex items-center justify-center gap-2 rounded-lg bg-brand px-4 text-sm font-semibold text-white transition hover:bg-brand-hover"
			>
				<Plus class="h-4 w-4" aria-hidden="true" />
				<span>Nuevo proyecto</span>
			</button>
		{/if}
	</header>

	{#if errorMessage}
		<div
			role="alert"
			class="flex items-start gap-2.5 rounded-lg border border-danger-border bg-danger-soft px-4 py-3 text-sm text-danger"
		>
			<AlertCircle class="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" />
			<span>{errorMessage}</span>
		</div>
	{/if}

	{#if successMessage}
		<div
			role="status"
			aria-live="polite"
			class="flex items-start gap-2.5 rounded-lg border border-brand-border bg-brand-soft px-4 py-3 text-sm text-brand"
		>
			<CheckCircle2 class="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" />
			<span>{successMessage}</span>
		</div>
	{/if}

	<!-- Create project form (Admin only) -->
	{#if session.isAdmin && showCreateForm}
		<section
			aria-labelledby="create-project-title"
			class="rounded-xl border border-brand-border bg-surface p-4 shadow-xs sm:p-5"
		>
			<div class="mb-4 flex items-center justify-between gap-2">
				<h2 id="create-project-title" class="text-base font-semibold text-ink">
					Crear nuevo proyecto
				</h2>
				<button
					type="button"
					onclick={() => (showCreateForm = false)}
					aria-label="Cerrar formulario"
					class="touch-target inline-flex items-center justify-center rounded-lg text-ink-muted hover:bg-surface-subtle"
				>
					<X class="h-4 w-4" aria-hidden="true" />
				</button>
			</div>

			<form onsubmit={handleCreate} class="space-y-4">
				<div class="grid gap-4 sm:grid-cols-2">
					<div class="sm:col-span-2">
						<label for="new-proj-name" class="mb-1.5 block text-sm font-medium text-ink">
							Nombre del proyecto
						</label>
						<input
							id="new-proj-name"
							type="text"
							bind:value={createName}
							required
							minlength="2"
							maxlength="160"
							placeholder="ej. Parque Barrial Norte"
							class="touch-target w-full rounded-lg border border-border bg-canvas px-3.5 text-sm text-ink focus:border-brand focus:bg-surface"
						/>
					</div>

					<div class="sm:col-span-2">
						<label for="new-proj-desc" class="mb-1.5 block text-sm font-medium text-ink">
							Descripción (opcional)
						</label>
						<textarea
							id="new-proj-desc"
							bind:value={createDescription}
							rows="2"
							maxlength="2000"
							placeholder="Alcance territorial, objetivo o notas de campo"
							class="w-full rounded-lg border border-border bg-canvas p-3 text-sm text-ink focus:border-brand focus:bg-surface"
						></textarea>
					</div>

					<div>
						<label for="new-proj-status" class="mb-1.5 block text-sm font-medium text-ink">
							Estado inicial
						</label>
						<select
							id="new-proj-status"
							bind:value={createStatus}
							class="touch-target w-full rounded-lg border border-border bg-canvas px-3 text-sm text-ink focus:border-brand focus:bg-surface"
						>
							<option value="draft">Borrador</option>
							<option value="active">Activo</option>
						</select>
					</div>

					<div>
						<label for="new-proj-mode" class="mb-1.5 block text-sm font-medium text-ink">
							Modalidad de relevamiento
						</label>
						<select
							id="new-proj-mode"
							bind:value={createMode}
							class="touch-target w-full rounded-lg border border-border bg-canvas px-3 text-sm text-ink focus:border-brand focus:bg-surface"
						>
							<option value="both">Encuesta y mapa (recomendado)</option>
							<option value="survey_only">Solo encuesta</option>
							<option value="map_only">Solo mapa</option>
						</select>
					</div>
				</div>

				<div class="flex flex-wrap justify-end gap-2">
					<button
						type="button"
						onclick={() => (showCreateForm = false)}
						class="touch-target rounded-lg border border-border bg-canvas px-4 text-sm font-medium text-ink hover:bg-surface-subtle"
					>
						Cancelar
					</button>
					<button
						type="submit"
						disabled={busy}
						class="touch-target rounded-lg bg-brand px-4 text-sm font-semibold text-white hover:bg-brand-hover disabled:opacity-60"
					>
						{busy ? 'Guardando…' : 'Crear proyecto'}
					</button>
				</div>
			</form>
		</section>
	{/if}

	<!-- Edit panel -->
	{#if session.isAdmin && editingProject}
		<section
			aria-labelledby="edit-project-title"
			class="rounded-xl border border-brand-border bg-surface p-4 shadow-xs sm:p-5"
		>
			<div class="mb-4 flex items-center justify-between gap-2">
				<h2 id="edit-project-title" class="text-base font-semibold text-ink">
					Editar proyecto · {editingProject.name}
				</h2>
				<button
					type="button"
					onclick={() => (editingProject = null)}
					aria-label="Cerrar edición"
					class="touch-target inline-flex items-center justify-center rounded-lg text-ink-muted hover:bg-surface-subtle"
				>
					<X class="h-4 w-4" aria-hidden="true" />
				</button>
			</div>

			<form onsubmit={handleUpdate} class="space-y-4">
				<div class="grid gap-4 sm:grid-cols-2">
					<div class="sm:col-span-2">
						<label for="edit-proj-name" class="mb-1.5 block text-sm font-medium text-ink">
							Nombre
						</label>
						<input
							id="edit-proj-name"
							type="text"
							bind:value={editName}
							required
							minlength="2"
							maxlength="160"
							class="touch-target w-full rounded-lg border border-border bg-canvas px-3.5 text-sm text-ink focus:border-brand focus:bg-surface"
						/>
					</div>

					<div class="sm:col-span-2">
						<label for="edit-proj-desc" class="mb-1.5 block text-sm font-medium text-ink">
							Descripción
						</label>
						<textarea
							id="edit-proj-desc"
							bind:value={editDescription}
							rows="2"
							maxlength="2000"
							class="w-full rounded-lg border border-border bg-canvas p-3 text-sm text-ink focus:border-brand focus:bg-surface"
						></textarea>
					</div>

					<div>
						<label for="edit-proj-status" class="mb-1.5 block text-sm font-medium text-ink">
							Estado
						</label>
						<select
							id="edit-proj-status"
							bind:value={editStatus}
							class="touch-target w-full rounded-lg border border-border bg-canvas px-3 text-sm text-ink focus:border-brand focus:bg-surface"
						>
							<option value="draft">Borrador</option>
							<option value="active">Activo</option>
							<option value="archived">Archivado</option>
						</select>
					</div>

					<div>
						<label for="edit-proj-mode" class="mb-1.5 block text-sm font-medium text-ink">
							Modalidad
						</label>
						<select
							id="edit-proj-mode"
							bind:value={editMode}
							class="touch-target w-full rounded-lg border border-border bg-canvas px-3 text-sm text-ink focus:border-brand focus:bg-surface"
						>
							<option value="both">Encuesta y mapa</option>
							<option value="survey_only">Solo encuesta</option>
							<option value="map_only">Solo mapa</option>
						</select>
					</div>
				</div>

				<div class="flex flex-wrap justify-end gap-2">
					<button
						type="button"
						onclick={() => (editingProject = null)}
						class="touch-target rounded-lg border border-border bg-canvas px-4 text-sm font-medium text-ink hover:bg-surface-subtle"
					>
						Cancelar
					</button>
					<button
						type="submit"
						disabled={busy}
						class="touch-target rounded-lg bg-brand px-4 text-sm font-semibold text-white hover:bg-brand-hover disabled:opacity-60"
					>
						{busy ? 'Guardando…' : 'Guardar cambios'}
					</button>
				</div>
			</form>
		</section>
	{/if}

	<!-- Clone panel -->
	{#if session.isAdmin && cloningProject}
		<section
			aria-labelledby="clone-project-title"
			class="rounded-xl border border-brand-border bg-surface p-4 shadow-xs sm:p-5"
		>
			<div class="mb-3 flex items-center justify-between gap-2">
				<h2 id="clone-project-title" class="text-base font-semibold text-ink">
					Clonar configuración de «{cloningProject.name}»
				</h2>
				<button
					type="button"
					onclick={() => (cloningProject = null)}
					aria-label="Cerrar clonación"
					class="touch-target inline-flex items-center justify-center rounded-lg text-ink-muted hover:bg-surface-subtle"
				>
					<X class="h-4 w-4" aria-hidden="true" />
				</button>
			</div>
			<p class="mb-4 text-xs leading-relaxed text-ink-muted">
				Se creará un proyecto nuevo en estado <strong>Borrador</strong> copiando únicamente la
				configuración básica y el área territorial (si existe). No se copian miembros, relevamientos,
				fotografías ni historial. En fases posteriores incluirá formularios y categorías.
			</p>
			<form onsubmit={handleClone} class="flex flex-col gap-3 sm:flex-row sm:items-end">
				<div class="flex-1">
					<label for="clone-name" class="mb-1.5 block text-sm font-medium text-ink">
						Nombre del proyecto duplicado
					</label>
					<input
						id="clone-name"
						type="text"
						bind:value={cloneName}
						required
						minlength="2"
						maxlength="160"
						class="touch-target w-full rounded-lg border border-border bg-canvas px-3.5 text-sm text-ink focus:border-brand focus:bg-surface"
					/>
				</div>
				<div class="flex gap-2">
					<button
						type="button"
						onclick={() => (cloningProject = null)}
						class="touch-target rounded-lg border border-border bg-canvas px-4 text-sm font-medium text-ink hover:bg-surface-subtle"
					>
						Cancelar
					</button>
					<button
						type="submit"
						disabled={busy}
						class="touch-target rounded-lg bg-brand px-4 text-sm font-semibold text-white hover:bg-brand-hover disabled:opacity-60"
					>
						{busy ? 'Clonando…' : 'Clonar'}
					</button>
				</div>
			</form>
		</section>
	{/if}

	<!-- Members panel -->
	{#if session.isAdmin && membersProject}
		<section
			aria-labelledby="members-panel-title"
			class="rounded-xl border border-brand-border bg-surface p-4 shadow-xs sm:p-5"
		>
			<div class="mb-4 flex items-center justify-between gap-2">
				<div>
					<h2 id="members-panel-title" class="text-base font-semibold text-ink">
						Miembros · {membersProject.name}
					</h2>
					<p class="text-xs text-ink-muted">
						Los facilitadores solo acceden a los proyectos donde figuran como miembros.
					</p>
				</div>
				<button
					type="button"
					onclick={() => (membersProject = null)}
					aria-label="Cerrar panel de miembros"
					class="touch-target inline-flex items-center justify-center rounded-lg text-ink-muted hover:bg-surface-subtle"
				>
					<X class="h-4 w-4" aria-hidden="true" />
				</button>
			</div>

			{#if loadingMembers}
				<p class="text-sm text-ink-muted">Cargando miembros…</p>
			{:else}
				<form onsubmit={handleAddMember} class="mb-4 flex flex-col gap-2 sm:flex-row">
					<label for="add-member-select" class="sr-only">Seleccionar usuario para asignar</label>
					<select
						id="add-member-select"
						bind:value={selectedUserId}
						class="touch-target flex-1 rounded-lg border border-border bg-canvas px-3 text-sm text-ink focus:border-brand focus:bg-surface"
					>
						<option value="">Seleccionar cuenta activa…</option>
						{#each availableUsersToAdd as u (u.id)}
							<option value={u.id}>
								{u.display_name} (@{u.login} · {roleLabel(u.role)})
							</option>
						{/each}
					</select>
					<button
						type="submit"
						disabled={!selectedUserId || busy}
						class="touch-target inline-flex items-center justify-center gap-2 rounded-lg bg-brand px-4 text-sm font-semibold text-white hover:bg-brand-hover disabled:opacity-50"
					>
						<UserPlus class="h-4 w-4" aria-hidden="true" />
						<span>Asignar</span>
					</button>
				</form>

				{#if members.length === 0}
					<p class="rounded-lg border border-dashed border-border px-4 py-4 text-sm text-ink-muted">
						Este proyecto todavía no tiene miembros asignados.
					</p>
				{:else}
					<ul class="divide-y divide-border rounded-lg border border-border">
						{#each members as m (m.user_id)}
							<li class="flex flex-wrap items-center justify-between gap-2 px-3.5 py-2.5">
								<div class="min-w-0">
									<p class="truncate text-sm font-medium text-ink">
										{m.display_name}
										{#if !m.active}
											<span class="ml-1 text-xs text-danger">(inactiva)</span>
										{/if}
									</p>
									<p class="truncate text-xs text-ink-muted">
										@{m.login} · {roleLabel(m.role)}
									</p>
								</div>
								{#if confirmRemoveMemberId === m.user_id}
									<div class="flex items-center gap-1.5">
										<button
											type="button"
											disabled={busy}
											onclick={() => handleRemoveMember(m.user_id)}
											class="touch-target rounded-lg bg-danger px-3 text-xs font-semibold text-white hover:bg-danger-hover"
										>
											Confirmar quitar
										</button>
										<button
											type="button"
											onclick={() => (confirmRemoveMemberId = null)}
											class="touch-target rounded-lg border border-border bg-canvas px-2.5 text-xs text-ink"
										>
											Cancelar
										</button>
									</div>
								{:else}
									<button
										type="button"
										disabled={busy}
										onclick={() => (confirmRemoveMemberId = m.user_id)}
										class="touch-target inline-flex items-center gap-1.5 rounded-lg border border-border px-3 text-xs font-medium text-danger hover:bg-danger-soft"
									>
										<Trash2 class="h-3.5 w-3.5" aria-hidden="true" />
										<span>Quitar</span>
									</button>
								{/if}
							</li>
						{/each}
					</ul>
				{/if}
			{/if}
		</section>
	{/if}

	<!-- Status filter -->
	<div class="flex flex-wrap gap-2" role="group" aria-label="Filtrar proyectos por estado">
		{#each [
			{ value: '', label: 'Todos' },
			{ value: 'active', label: 'Activos' },
			{ value: 'draft', label: 'Borradores' },
			{ value: 'archived', label: 'Archivados' }
		] as tab (tab.label)}
			<button
				type="button"
				onclick={() => setFilter(tab.value as ProjectStatus | '')}
				aria-pressed={filterStatus === tab.value}
				class="touch-target rounded-lg border px-3.5 text-sm font-medium transition {filterStatus ===
				tab.value
					? 'border-brand bg-brand-soft text-brand'
					: 'border-border bg-surface text-ink-muted hover:text-ink'}"
			>
				{tab.label}
			</button>
		{/each}
	</div>

	<!-- Projects list -->
	{#if loading}
		<div class="rounded-xl border border-border bg-surface p-6 text-sm text-ink-muted">
			Cargando proyectos…
		</div>
	{:else if projects.length === 0}
		<div class="rounded-xl border border-dashed border-border bg-surface p-6 text-center">
			<p class="text-sm font-medium text-ink">No hay proyectos para mostrar.</p>
			<p class="mt-1 text-xs text-ink-muted">
				{#if session.isAdmin}
					Crea un nuevo proyecto o cambia el filtro de estado.
				{:else}
					No tienes proyectos asignados en este estado.
				{/if}
			</p>
		</div>
	{:else}
		<div class="grid gap-3">
			{#each projects as project (project.id)}
				{@const isSelected = session.activeProjectId === project.id}
				<article
					class="rounded-xl border bg-surface p-4 shadow-xs transition sm:p-5 {isSelected
						? 'border-brand ring-1 ring-brand-border'
						: 'border-border'}"
				>
					<div class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
						<div class="min-w-0 flex-1">
							<div class="flex flex-wrap items-center gap-2">
								<h3 class="text-base font-semibold text-ink">{project.name}</h3>
								<span
									class="inline-flex items-center rounded-full border px-2.5 py-0.5 text-xs font-medium {statusBadgeClass(
										project.status
									)}"
								>
									{statusLabel(project.status)}
								</span>
								{#if isSelected}
									<span
										class="inline-flex items-center gap-1 rounded-full bg-brand px-2.5 py-0.5 text-xs font-medium text-white"
									>
										<Check class="h-3 w-3" aria-hidden="true" />
										Activo en sesión
									</span>
								{/if}
							</div>

							{#if project.description}
								<p class="mt-1.5 text-sm leading-relaxed text-ink-muted">
									{project.description}
								</p>
							{/if}

							<p class="mt-2.5 text-xs text-ink-muted">
								Modalidad: <span class="font-medium text-ink"
									>{modeLabel(project.config?.participation_mode)}</span
								>
								· Miembros: <span class="font-medium text-ink tabular-nums"
									>{project.member_count}</span
								>
								· Creado: {formatDate(project.created_at)}
							</p>
						</div>

						<div class="flex flex-wrap items-center gap-2">
							{#if !isSelected}
								<button
									type="button"
									onclick={() => session.selectProject(project.id)}
									class="touch-target rounded-lg border border-brand bg-brand-soft px-3 text-xs font-semibold text-brand hover:bg-brand hover:text-white"
								>
									Seleccionar
								</button>
							{/if}

							{#if session.isAdmin}
								<button
									type="button"
									onclick={() => openMembers(project)}
									class="touch-target inline-flex items-center gap-1.5 rounded-lg border border-border bg-canvas px-3 text-xs font-medium text-ink hover:bg-surface-subtle"
								>
									<Users class="h-3.5 w-3.5" aria-hidden="true" />
									<span>Miembros</span>
								</button>

								<button
									type="button"
									onclick={() => openEdit(project)}
									class="touch-target inline-flex items-center gap-1.5 rounded-lg border border-border bg-canvas px-3 text-xs font-medium text-ink hover:bg-surface-subtle"
								>
									<Pencil class="h-3.5 w-3.5" aria-hidden="true" />
									<span>Editar</span>
								</button>

								<button
									type="button"
									onclick={() => openClone(project)}
									class="touch-target inline-flex items-center gap-1.5 rounded-lg border border-border bg-canvas px-3 text-xs font-medium text-ink hover:bg-surface-subtle"
								>
									<Copy class="h-3.5 w-3.5" aria-hidden="true" />
									<span>Clonar</span>
								</button>

								{#if project.status !== 'archived'}
									{#if confirmArchiveId === project.id}
										<button
											type="button"
											disabled={busy}
											onclick={() => handleArchive(project)}
											class="touch-target rounded-lg bg-accent px-3 text-xs font-semibold text-white"
										>
											Confirmar archivo
										</button>
										<button
											type="button"
											onclick={() => (confirmArchiveId = null)}
											class="touch-target rounded-lg border border-border bg-canvas px-2.5 text-xs text-ink"
										>
											Cancelar
										</button>
									{:else}
										<button
											type="button"
											disabled={busy}
											onclick={() => (confirmArchiveId = project.id)}
											class="touch-target inline-flex items-center gap-1.5 rounded-lg border border-border bg-canvas px-3 text-xs font-medium text-accent hover:bg-accent-soft"
										>
											<Archive class="h-3.5 w-3.5" aria-hidden="true" />
											<span>Archivar</span>
										</button>
									{/if}
								{/if}
							{/if}
						</div>
					</div>
				</article>
			{/each}
		</div>
	{/if}
</div>
