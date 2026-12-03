<script lang="ts">
	import { onMount } from 'svelte';
	import {
		UserPlus,
		Pencil,
		KeyRound,
		UserX,
		X,
		ShieldAlert,
		AlertCircle,
		CheckCircle2
	} from '@lucide/svelte';
	import { api, ApiClientError } from '$lib/api';
	import { session } from '$lib/session.svelte';
	import { formatDate, roleLabel } from '$lib/format';
	import type { UserDto, UserRole } from '$lib/types';

	let users = $state<UserDto[]>([]);
	let loading = $state(true);
	let busy = $state(false);
	let errorMessage = $state('');
	let successMessage = $state('');

	// Create form
	let showCreate = $state(false);
	let newLogin = $state('');
	let newDisplayName = $state('');
	let newRole = $state<UserRole>('facilitator');
	let newPassword = $state('');
	let newActive = $state(true);

	// Edit form
	let editingUser = $state<UserDto | null>(null);
	let editLogin = $state('');
	let editDisplayName = $state('');
	let editRole = $state<UserRole>('facilitator');
	let editActive = $state(true);

	// Reset password form
	let resetUser = $state<UserDto | null>(null);
	let resetPassword = $state('');
	let confirmRemoveUserId = $state<string | null>(null);

	onMount(() => {
		if (session.isAdmin) {
			loadUsers();
		} else {
			loading = false;
		}
	});

	function clearFeedback() {
		errorMessage = '';
		successMessage = '';
	}

	async function loadUsers() {
		loading = true;
		errorMessage = '';
		try {
			const res = await api.users.list();
			users = res.users;
		} catch (err) {
			errorMessage = err instanceof ApiClientError ? err.message : 'Error cargando cuentas.';
		} finally {
			loading = false;
		}
	}

	async function handleCreate(event: SubmitEvent) {
		event.preventDefault();
		clearFeedback();
		busy = true;
		try {
			const created = await api.users.create({
				login: newLogin.trim(),
				display_name: newDisplayName.trim(),
				password: newPassword,
				role: newRole,
				active: newActive
			});
			newLogin = '';
			newDisplayName = '';
			newPassword = '';
			newRole = 'facilitator';
			newActive = true;
			showCreate = false;
			successMessage = `Cuenta «@${created.login}» creada como ${roleLabel(created.role)}.`;
			await loadUsers();
		} catch (err) {
			errorMessage = err instanceof ApiClientError ? err.message : 'No se pudo crear la cuenta.';
		} finally {
			busy = false;
		}
	}

	function openEdit(user: UserDto) {
		clearFeedback();
		editingUser = user;
		resetUser = null;
		showCreate = false;
		editLogin = user.login;
		editDisplayName = user.display_name;
		editRole = user.role;
		editActive = user.active;
	}

	async function handleUpdate(event: SubmitEvent) {
		event.preventDefault();
		if (!editingUser) return;
		clearFeedback();
		busy = true;
		try {
			const updated = await api.users.update(editingUser.id, {
				login: editLogin.trim(),
				display_name: editDisplayName.trim(),
				role: editRole,
				active: editActive
			});
			editingUser = null;
			if (updated.id === session.user?.id) {
				session.user = {
					id: updated.id,
					login: updated.login,
					display_name: updated.display_name,
					role: updated.role,
					active: updated.active
				};
			}
			successMessage = `Cuenta «@${updated.login}» actualizada.`;
			await loadUsers();
		} catch (err) {
			errorMessage =
				err instanceof ApiClientError ? err.message : 'No se pudo actualizar la cuenta.';
		} finally {
			busy = false;
		}
	}

	function openReset(user: UserDto) {
		clearFeedback();
		resetUser = user;
		editingUser = null;
		showCreate = false;
		resetPassword = '';
	}

	async function handleResetPassword(event: SubmitEvent) {
		event.preventDefault();
		if (!resetUser) return;
		clearFeedback();
		busy = true;
		try {
			const res = await api.users.resetPassword(resetUser.id, resetPassword);
			resetUser = null;
			resetPassword = '';
			successMessage = res.message;
		} catch (err) {
			errorMessage =
				err instanceof ApiClientError ? err.message : 'No se pudo restablecer la contraseña.';
		} finally {
			busy = false;
		}
	}

	async function handleRemoveOrDeactivate(user: UserDto) {
		clearFeedback();
		busy = true;
		try {
			const res = await api.users.remove(user.id);
			confirmRemoveUserId = null;
			successMessage = res.message;
			await loadUsers();
		} catch (err) {
			errorMessage =
				err instanceof ApiClientError ? err.message : 'No se pudo completar la operación.';
		} finally {
			busy = false;
		}
	}
</script>

<svelte:head>
	<title>Cuentas · Territorio</title>
</svelte:head>

{#if !session.isAdmin}
	<section
		role="alert"
		class="rounded-xl border border-danger-border bg-danger-soft p-6 text-danger"
	>
		<div class="flex items-start gap-3">
			<ShieldAlert class="mt-0.5 h-5 w-5 shrink-0" aria-hidden="true" />
			<div>
				<h1 class="text-lg font-semibold">Acceso restringido (403)</h1>
				<p class="mt-1 text-sm">
					La administración de cuentas es exclusiva para el rol Administrador. Esta restricción
					también se exige en cada endpoint del servidor.
				</p>
				<a
					href="/"
					class="touch-target mt-4 inline-flex items-center rounded-lg bg-surface px-4 text-sm font-medium text-ink ring-1 ring-border"
				>
					Volver al inicio
				</a>
			</div>
		</div>
	</section>
{:else}
	<div class="space-y-5">
		<header class="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
			<div>
				<h1 class="text-2xl font-semibold tracking-tight text-ink">Cuentas del equipo</h1>
				<p class="mt-0.5 text-sm text-ink-muted">
					Gestión exclusiva para administradores. Se protege el último administrador activo y el
					historial referenciado.
				</p>
			</div>

			<button
				type="button"
				onclick={() => {
					clearFeedback();
					showCreate = !showCreate;
					editingUser = null;
					resetUser = null;
				}}
				class="touch-target inline-flex items-center justify-center gap-2 rounded-lg bg-brand px-4 text-sm font-semibold text-white transition hover:bg-brand-hover"
			>
				<UserPlus class="h-4 w-4" aria-hidden="true" />
				<span>Nueva cuenta</span>
			</button>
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

		<!-- Create account form -->
		{#if showCreate}
			<section
				aria-labelledby="create-user-heading"
				class="rounded-xl border border-brand-border bg-surface p-4 shadow-xs sm:p-5"
			>
				<div class="mb-4 flex items-center justify-between gap-2">
					<h2 id="create-user-heading" class="text-base font-semibold text-ink">
						Crear nueva cuenta
					</h2>
					<button
						type="button"
						onclick={() => (showCreate = false)}
						aria-label="Cerrar formulario"
						class="touch-target inline-flex items-center justify-center rounded-lg text-ink-muted hover:bg-surface-subtle"
					>
						<X class="h-4 w-4" aria-hidden="true" />
					</button>
				</div>

				<form onsubmit={handleCreate} class="space-y-4">
					<div class="grid gap-4 sm:grid-cols-2">
						<div>
							<label for="new-user-login" class="mb-1.5 block text-sm font-medium text-ink">
								Usuario (login)
							</label>
							<input
								id="new-user-login"
								type="text"
								bind:value={newLogin}
								required
								minlength="3"
								maxlength="64"
								autocapitalize="none"
								placeholder="ej. facilitador.ana"
								class="touch-target w-full rounded-lg border border-border bg-canvas px-3.5 text-sm text-ink focus:border-brand focus:bg-surface"
							/>
						</div>

						<div>
							<label for="new-user-name" class="mb-1.5 block text-sm font-medium text-ink">
								Nombre visible
							</label>
							<input
								id="new-user-name"
								type="text"
								bind:value={newDisplayName}
								required
								maxlength="120"
								placeholder="ej. Ana Gómez"
								class="touch-target w-full rounded-lg border border-border bg-canvas px-3.5 text-sm text-ink focus:border-brand focus:bg-surface"
							/>
						</div>

						<div>
							<label for="new-user-role" class="mb-1.5 block text-sm font-medium text-ink">
								Rol
							</label>
							<select
								id="new-user-role"
								bind:value={newRole}
								class="touch-target w-full rounded-lg border border-border bg-canvas px-3 text-sm text-ink focus:border-brand focus:bg-surface"
							>
								<option value="facilitator">Facilitador</option>
								<option value="admin">Administrador</option>
							</select>
						</div>

						<div>
							<label for="new-user-password" class="mb-1.5 block text-sm font-medium text-ink">
								Contraseña inicial (mínimo 12 caracteres)
							</label>
							<input
								id="new-user-password"
								type="password"
								bind:value={newPassword}
								required
								minlength="12"
								autocomplete="new-password"
								class="touch-target w-full rounded-lg border border-border bg-canvas px-3.5 text-sm text-ink focus:border-brand focus:bg-surface"
							/>
						</div>
					</div>

					<label class="flex min-h-11 items-center gap-2.5 text-sm text-ink">
						<input
							type="checkbox"
							bind:checked={newActive}
							class="h-4 w-4 rounded border-border text-brand"
						/>
						<span>Cuenta activa inmediatamente</span>
					</label>

					<div class="flex flex-wrap justify-end gap-2">
						<button
							type="button"
							onclick={() => (showCreate = false)}
							class="touch-target rounded-lg border border-border bg-canvas px-4 text-sm font-medium text-ink hover:bg-surface-subtle"
						>
							Cancelar
						</button>
						<button
							type="submit"
							disabled={busy}
							class="touch-target rounded-lg bg-brand px-4 text-sm font-semibold text-white hover:bg-brand-hover disabled:opacity-60"
						>
							{busy ? 'Creando…' : 'Crear cuenta'}
						</button>
					</div>
				</form>
			</section>
		{/if}

		<!-- Edit account panel -->
		{#if editingUser}
			<section
				aria-labelledby="edit-user-heading"
				class="rounded-xl border border-brand-border bg-surface p-4 shadow-xs sm:p-5"
			>
				<div class="mb-4 flex items-center justify-between gap-2">
					<h2 id="edit-user-heading" class="text-base font-semibold text-ink">
						Editar cuenta · @{editingUser.login}
					</h2>
					<button
						type="button"
						onclick={() => (editingUser = null)}
						aria-label="Cerrar edición"
						class="touch-target inline-flex items-center justify-center rounded-lg text-ink-muted hover:bg-surface-subtle"
					>
						<X class="h-4 w-4" aria-hidden="true" />
					</button>
				</div>

				<form onsubmit={handleUpdate} class="space-y-4">
					<div class="grid gap-4 sm:grid-cols-2">
						<div>
							<label for="edit-user-login" class="mb-1.5 block text-sm font-medium text-ink">
								Usuario
							</label>
							<input
								id="edit-user-login"
								type="text"
								bind:value={editLogin}
								required
								minlength="3"
								maxlength="64"
								class="touch-target w-full rounded-lg border border-border bg-canvas px-3.5 text-sm text-ink focus:border-brand focus:bg-surface"
							/>
						</div>

						<div>
							<label for="edit-user-name" class="mb-1.5 block text-sm font-medium text-ink">
								Nombre visible
							</label>
							<input
								id="edit-user-name"
								type="text"
								bind:value={editDisplayName}
								required
								maxlength="120"
								class="touch-target w-full rounded-lg border border-border bg-canvas px-3.5 text-sm text-ink focus:border-brand focus:bg-surface"
							/>
						</div>

						<div>
							<label for="edit-user-role" class="mb-1.5 block text-sm font-medium text-ink">
								Rol
							</label>
							<select
								id="edit-user-role"
								bind:value={editRole}
								class="touch-target w-full rounded-lg border border-border bg-canvas px-3 text-sm text-ink focus:border-brand focus:bg-surface"
							>
								<option value="facilitator">Facilitador</option>
								<option value="admin">Administrador</option>
							</select>
						</div>

						<div class="flex items-end">
							<label class="flex min-h-11 items-center gap-2.5 text-sm text-ink">
								<input
									type="checkbox"
									bind:checked={editActive}
									class="h-4 w-4 rounded border-border text-brand"
								/>
								<span>Cuenta activa (desactivar revoca sesiones)</span>
							</label>
						</div>
					</div>

					<div class="flex flex-wrap justify-end gap-2">
						<button
							type="button"
							onclick={() => (editingUser = null)}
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

		<!-- Reset password panel -->
		{#if resetUser}
			<section
				aria-labelledby="reset-pwd-heading"
				class="rounded-xl border border-brand-border bg-surface p-4 shadow-xs sm:p-5"
			>
				<div class="mb-3 flex items-center justify-between gap-2">
					<h2 id="reset-pwd-heading" class="text-base font-semibold text-ink">
						Restablecer contraseña · @{resetUser.login}
					</h2>
					<button
						type="button"
						onclick={() => (resetUser = null)}
						aria-label="Cerrar panel"
						class="touch-target inline-flex items-center justify-center rounded-lg text-ink-muted hover:bg-surface-subtle"
					>
						<X class="h-4 w-4" aria-hidden="true" />
					</button>
				</div>
				<p class="mb-4 text-xs text-ink-muted">
					Al guardar una nueva contraseña se revocan automáticamente todas las sesiones abiertas de
					esta cuenta.
				</p>
				<form onsubmit={handleResetPassword} class="flex flex-col gap-3 sm:flex-row sm:items-end">
					<div class="flex-1">
						<label for="reset-pwd-input" class="mb-1.5 block text-sm font-medium text-ink">
							Nueva contraseña (mínimo 12 caracteres)
						</label>
						<input
							id="reset-pwd-input"
							type="password"
							bind:value={resetPassword}
							required
							minlength="12"
							autocomplete="new-password"
							class="touch-target w-full rounded-lg border border-border bg-canvas px-3.5 text-sm text-ink focus:border-brand focus:bg-surface"
						/>
					</div>
					<div class="flex gap-2">
						<button
							type="button"
							onclick={() => (resetUser = null)}
							class="touch-target rounded-lg border border-border bg-canvas px-4 text-sm font-medium text-ink hover:bg-surface-subtle"
						>
							Cancelar
						</button>
						<button
							type="submit"
							disabled={busy}
							class="touch-target rounded-lg bg-brand px-4 text-sm font-semibold text-white hover:bg-brand-hover disabled:opacity-60"
						>
							{busy ? 'Actualizando…' : 'Actualizar clave'}
						</button>
					</div>
				</form>
			</section>
		{/if}

		<!-- Users list (cards on mobile, clean table on desktop) -->
		{#if loading}
			<div class="rounded-xl border border-border bg-surface p-6 text-sm text-ink-muted">
				Cargando cuentas…
			</div>
		{:else}
			<div class="space-y-3 md:hidden">
				{#each users as u (u.id)}
					<article class="rounded-xl border border-border bg-surface p-4 shadow-xs">
						<div class="flex items-start justify-between gap-2">
							<div class="min-w-0">
								<p class="truncate font-semibold text-ink">{u.display_name}</p>
								<p class="truncate text-xs text-ink-muted">@{u.login}</p>
							</div>
							<span
								class="shrink-0 rounded-full border px-2 py-0.5 text-xs font-medium {u.active
									? 'border-brand-border bg-brand-soft text-brand'
									: 'border-danger-border bg-danger-soft text-danger'}"
							>
								{u.active ? 'Activa' : 'Inactiva'}
							</span>
						</div>
						<p class="mt-2 text-xs text-ink-muted">
							{roleLabel(u.role)} · Proyectos: <span class="tabular-nums">{u.project_count}</span> ·
							Alta: {formatDate(u.created_at)}
						</p>
						<div class="mt-3 flex flex-wrap gap-2">
							<button
								type="button"
								onclick={() => openEdit(u)}
								class="touch-target inline-flex items-center gap-1.5 rounded-lg border border-border bg-canvas px-3 text-xs font-medium text-ink"
							>
								<Pencil class="h-3.5 w-3.5" aria-hidden="true" />
								<span>Editar</span>
							</button>
							<button
								type="button"
								onclick={() => openReset(u)}
								class="touch-target inline-flex items-center gap-1.5 rounded-lg border border-border bg-canvas px-3 text-xs font-medium text-ink"
							>
								<KeyRound class="h-3.5 w-3.5" aria-hidden="true" />
								<span>Clave</span>
							</button>
							{#if u.id !== session.user?.id}
								{#if confirmRemoveUserId === u.id}
									<button
										type="button"
										disabled={busy}
										onclick={() => handleRemoveOrDeactivate(u)}
										class="touch-target rounded-lg bg-danger px-3 text-xs font-semibold text-white"
									>
										Confirmar baja
									</button>
									<button
										type="button"
										onclick={() => (confirmRemoveUserId = null)}
										class="touch-target rounded-lg border border-border bg-canvas px-2.5 text-xs text-ink"
									>
										Cancelar
									</button>
								{:else}
									<button
										type="button"
										disabled={busy}
										onclick={() => (confirmRemoveUserId = u.id)}
										class="touch-target inline-flex items-center gap-1.5 rounded-lg border border-danger-border bg-danger-soft px-3 text-xs font-medium text-danger"
									>
										<UserX class="h-3.5 w-3.5" aria-hidden="true" />
										<span>Desactivar / Eliminar</span>
									</button>
								{/if}
							{/if}
						</div>
					</article>
				{/each}
			</div>

			<div class="hidden overflow-x-auto rounded-xl border border-border bg-surface shadow-xs md:block">
				<table class="w-full border-collapse text-left text-sm">
					<thead>
						<tr class="border-b border-border bg-surface-subtle/60 text-xs font-semibold text-ink-muted uppercase">
							<th class="px-4 py-3">Cuenta</th>
							<th class="px-4 py-3">Rol</th>
							<th class="px-4 py-3">Estado</th>
							<th class="px-4 py-3">Proyectos</th>
							<th class="px-4 py-3 text-right">Acciones</th>
						</tr>
					</thead>
					<tbody class="divide-y divide-border">
						{#each users as u (u.id)}
							<tr class="hover:bg-canvas/50">
								<td class="px-4 py-3">
									<p class="font-medium text-ink">{u.display_name}</p>
									<p class="text-xs text-ink-muted">@{u.login}</p>
								</td>
								<td class="px-4 py-3 text-ink-muted">{roleLabel(u.role)}</td>
								<td class="px-4 py-3">
									<span
										class="inline-flex rounded-full border px-2.5 py-0.5 text-xs font-medium {u.active
											? 'border-brand-border bg-brand-soft text-brand'
											: 'border-danger-border bg-danger-soft text-danger'}"
									>
										{u.active ? 'Activa' : 'Inactiva'}
									</span>
								</td>
								<td class="px-4 py-3 tabular-nums text-ink-muted">{u.project_count}</td>
								<td class="px-4 py-3">
									<div class="flex justify-end gap-1.5">
										<button
											type="button"
											onclick={() => openEdit(u)}
											class="touch-target inline-flex items-center gap-1.5 rounded-lg border border-border bg-canvas px-3 text-xs font-medium text-ink hover:bg-surface-subtle"
										>
											<Pencil class="h-3.5 w-3.5" aria-hidden="true" />
											<span>Editar</span>
										</button>
										<button
											type="button"
											onclick={() => openReset(u)}
											class="touch-target inline-flex items-center gap-1.5 rounded-lg border border-border bg-canvas px-3 text-xs font-medium text-ink hover:bg-surface-subtle"
										>
											<KeyRound class="h-3.5 w-3.5" aria-hidden="true" />
											<span>Clave</span>
										</button>
										{#if u.id !== session.user?.id}
											{#if confirmRemoveUserId === u.id}
												<button
													type="button"
													disabled={busy}
													onclick={() => handleRemoveOrDeactivate(u)}
													class="touch-target rounded-lg bg-danger px-3 text-xs font-semibold text-white hover:bg-danger-hover"
												>
													Confirmar
												</button>
												<button
													type="button"
													onclick={() => (confirmRemoveUserId = null)}
													class="touch-target rounded-lg border border-border bg-canvas px-2.5 text-xs text-ink"
												>
													Cancelar
												</button>
											{:else}
												<button
													type="button"
													disabled={busy}
													onclick={() => (confirmRemoveUserId = u.id)}
													class="touch-target inline-flex items-center gap-1.5 rounded-lg border border-danger-border bg-danger-soft px-3 text-xs font-medium text-danger hover:bg-danger hover:text-white"
												>
													<UserX class="h-3.5 w-3.5" aria-hidden="true" />
													<span>Baja</span>
												</button>
											{/if}
										{/if}
									</div>
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		{/if}
	</div>
{/if}
