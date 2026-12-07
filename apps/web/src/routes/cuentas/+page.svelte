<script lang="ts">
	import { onMount } from 'svelte';
	import {
		UserPlus,
		Pencil,
		KeyRound,
		UserX,
		ShieldAlert,
		AlertCircle,
		CheckCircle2,
		Eye,
		EyeOff
	} from '@lucide/svelte';
	import { api, ApiClientError } from '$lib/api';
	import { session } from '$lib/session.svelte';
	import ModalDialog from '$lib/components/ModalDialog.svelte';
	import { formatDate, roleLabel } from '$lib/format';
	import type { UserDto, UserRole } from '$lib/types';

	let users = $state<UserDto[]>([]);
	let loading = $state(true);
	let busy = $state(false);
	let errorMessage = $state('');
	let successMessage = $state('');

	// Create modal
	let showCreateModal = $state(false);
	let newLogin = $state('');
	let newDisplayName = $state('');
	let newRole = $state<UserRole>('facilitator');
	let newPassword = $state('');
	let newActive = $state(true);
	let showNewPass = $state(false);

	// Edit modal
	let editingUser = $state<UserDto | null>(null);
	let editLogin = $state('');
	let editDisplayName = $state('');
	let editRole = $state<UserRole>('facilitator');
	let editActive = $state(true);

	// Reset password modal
	let resetUser = $state<UserDto | null>(null);
	let resetPassword = $state('');
	let showResetPass = $state(false);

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
			showNewPass = false;
			showCreateModal = false;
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
		resetPassword = '';
		showResetPass = false;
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
		class="rounded-2xl border border-danger-border bg-danger-soft p-6 text-danger"
	>
		<div class="flex items-start gap-3">
			<ShieldAlert class="mt-0.5 h-5 w-5 shrink-0" aria-hidden="true" />
			<div>
				<h1 class="font-display text-lg font-bold">Acceso restringido</h1>
				<p class="mt-1 text-sm">
					La administración de cuentas es exclusiva para administradores.
				</p>
				<a
					href="/"
					class="touch-target mt-4 inline-flex items-center rounded-xl bg-surface px-4 text-sm font-semibold text-ink ring-1 ring-border"
				>
					Volver al inicio
				</a>
			</div>
		</div>
	</section>
{:else}
	<div class="space-y-6">
		<header class="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
			<div>
				<h1 class="font-display text-2xl font-bold tracking-tight text-ink">Cuentas del equipo</h1>
				<p class="mt-0.5 text-sm text-ink-muted">
					Alta, edición y control de acceso de facilitadores y administradores.
				</p>
			</div>

			<button
				type="button"
				onclick={() => {
					clearFeedback();
					showCreateModal = true;
				}}
				class="touch-target inline-flex items-center justify-center gap-2 rounded-xl bg-brand px-4 text-sm font-semibold text-white shadow-(--shadow-xs) transition hover:bg-brand-hover"
			>
				<UserPlus class="h-4 w-4" aria-hidden="true" />
				<span>Nueva cuenta</span>
			</button>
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

		{#if loading}
			<div class="rounded-2xl border border-border bg-surface p-8 text-center text-sm text-ink-muted">
				Cargando cuentas…
			</div>
		{:else}
			<section class="overflow-hidden rounded-2xl border border-border bg-surface shadow-(--shadow-xs)">
				<div class="table-wrap">
					<table class="w-full border-collapse text-left text-sm">
						<thead>
							<tr class="border-b border-border bg-canvas/60 text-[11px] font-semibold tracking-wider text-ink-subtle uppercase">
								<th scope="col" class="px-5 py-3">Usuario</th>
								<th scope="col" class="px-4 py-3">Rol</th>
								<th scope="col" class="px-4 py-3">Estado</th>
								<th scope="col" class="px-4 py-3">Proyectos</th>
								<th scope="col" class="px-4 py-3">Creada</th>
								<th scope="col" class="px-5 py-3 text-right">Acciones</th>
							</tr>
						</thead>
						<tbody class="divide-y divide-border">
							{#each users as user (user.id)}
								<tr class="transition hover:bg-canvas/50">
									<td class="px-5 py-3.5">
										<p class="font-semibold text-ink">{user.display_name}</p>
										<p class="text-xs text-ink-muted">@{user.login}</p>
									</td>
									<td class="px-4 py-3.5">
										<span
											class="inline-flex rounded-full border px-2.5 py-0.5 text-xs font-semibold {user.role ===
											'admin'
												? 'border-[#e7c9ae] bg-accent-soft text-accent'
												: 'border-brand-border bg-brand-soft text-brand'}"
										>
											{roleLabel(user.role)}
										</span>
									</td>
									<td class="px-4 py-3.5">
										<span
											class="inline-flex rounded-full border px-2.5 py-0.5 text-xs font-semibold {user.active
												? 'border-brand-border bg-brand-soft text-brand'
												: 'border-border bg-surface-subtle text-ink-muted'}"
										>
											{user.active ? 'Activa' : 'Inactiva'}
										</span>
									</td>
									<td class="tabular-nums px-4 py-3.5 text-xs text-ink-muted">
										{user.project_count}
									</td>
									<td class="tabular-nums px-4 py-3.5 text-xs text-ink-muted">
										{formatDate(user.created_at)}
									</td>
									<td class="px-5 py-3.5">
										<div class="flex flex-wrap items-center justify-end gap-1.5">
											<button
												type="button"
												onclick={() => openEdit(user)}
												class="inline-flex h-9 items-center gap-1 rounded-lg border border-border bg-canvas px-2.5 text-xs font-medium text-ink hover:bg-surface-subtle"
											>
												<Pencil class="h-3.5 w-3.5" aria-hidden="true" />
												<span>Editar</span>
											</button>
											<button
												type="button"
												onclick={() => openReset(user)}
												class="inline-flex h-9 items-center gap-1 rounded-lg border border-border bg-canvas px-2.5 text-xs font-medium text-ink hover:bg-surface-subtle"
											>
												<KeyRound class="h-3.5 w-3.5" aria-hidden="true" />
												<span>Clave</span>
											</button>
											{#if confirmRemoveUserId === user.id}
												<button
													type="button"
													disabled={busy}
													onclick={() => handleRemoveOrDeactivate(user)}
													class="h-9 rounded-lg bg-danger px-2.5 text-xs font-semibold text-white"
												>
													Confirmar
												</button>
												<button
													type="button"
													onclick={() => (confirmRemoveUserId = null)}
													class="h-9 rounded-lg border border-border px-2 text-xs text-ink-muted"
												>
													Cancelar
												</button>
											{:else}
												<button
													type="button"
													onclick={() => (confirmRemoveUserId = user.id)}
													aria-label="Desactivar o eliminar a {user.display_name}"
													class="inline-flex h-9 items-center gap-1 rounded-lg border border-border bg-canvas px-2.5 text-xs font-medium text-danger hover:bg-danger-soft"
												>
													<UserX class="h-3.5 w-3.5" aria-hidden="true" />
												</button>
											{/if}
										</div>
									</td>
								</tr>
							{/each}
						</tbody>
					</table>
				</div>
			</section>
		{/if}
	</div>

	<!-- Create Account Modal -->
	<ModalDialog bind:open={showCreateModal} title="Nueva cuenta" size="md">
		<form onsubmit={handleCreate} class="space-y-4">
			<div class="grid gap-3 sm:grid-cols-2">
				<div>
					<label for="new-login" class="mb-1.5 block text-sm font-medium text-ink">Usuario</label>
					<input
						id="new-login"
						type="text"
						bind:value={newLogin}
						required
						minlength="3"
						maxlength="64"
						autocapitalize="none"
						autocorrect="off"
						spellcheck="false"
						placeholder="ej. maria.gomez"
						class="touch-target w-full rounded-xl border border-border bg-canvas px-3 text-sm text-ink focus:border-brand focus:bg-surface"
					/>
				</div>
				<div>
					<label for="new-display-name" class="mb-1.5 block text-sm font-medium text-ink">
						Nombre visible
					</label>
					<input
						id="new-display-name"
						type="text"
						bind:value={newDisplayName}
						required
						minlength="2"
						maxlength="120"
						placeholder="Ej. María Gómez"
						class="touch-target w-full rounded-xl border border-border bg-canvas px-3 text-sm text-ink focus:border-brand focus:bg-surface"
					/>
				</div>
			</div>

			<div class="grid gap-3 sm:grid-cols-2">
				<div>
					<label for="new-role" class="mb-1.5 block text-sm font-medium text-ink">Rol</label>
					<select
						id="new-role"
						bind:value={newRole}
						class="touch-target w-full rounded-xl border border-border bg-canvas px-3 text-sm text-ink"
					>
						<option value="facilitator">Facilitador</option>
						<option value="admin">Administrador</option>
					</select>
				</div>
				<div>
					<label for="new-password" class="mb-1.5 block text-sm font-medium text-ink">
						Contraseña (mín. 12)
					</label>
					<div class="relative">
						<input
							id="new-password"
							type={showNewPass ? 'text' : 'password'}
							bind:value={newPassword}
							required
							minlength="12"
							autocomplete="new-password"
							class="touch-target w-full rounded-xl border border-border bg-canvas pr-10 pl-3 text-sm text-ink focus:border-brand focus:bg-surface"
						/>
						<button
							type="button"
							onclick={() => (showNewPass = !showNewPass)}
							aria-pressed={showNewPass}
							aria-label={showNewPass ? 'Ocultar contraseña' : 'Mostrar contraseña'}
							class="absolute top-1/2 right-1.5 inline-flex h-8 w-8 -translate-y-1/2 items-center justify-center rounded-lg text-ink-muted hover:bg-surface-subtle"
						>
							{#if showNewPass}
								<EyeOff class="h-4 w-4" aria-hidden="true" />
							{:else}
								<Eye class="h-4 w-4" aria-hidden="true" />
							{/if}
						</button>
					</div>
				</div>
			</div>

			<label class="inline-flex items-center gap-2 text-sm text-ink">
				<input type="checkbox" bind:checked={newActive} class="h-4 w-4 accent-brand" />
				<span>Cuenta activa</span>
			</label>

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
					{busy ? 'Creando…' : 'Crear cuenta'}
				</button>
			</div>
		</form>
	</ModalDialog>

	<!-- Edit Account Modal -->
	<ModalDialog
		open={editingUser !== null}
		title="Editar cuenta"
		subtitle={editingUser ? `@${editingUser.login}` : ''}
		onclose={() => (editingUser = null)}
	>
		<form onsubmit={handleUpdate} class="space-y-4">
			<div>
				<label for="edit-login" class="mb-1.5 block text-sm font-medium text-ink">Usuario</label>
				<input
					id="edit-login"
					type="text"
					bind:value={editLogin}
					required
					minlength="3"
					maxlength="64"
					autocapitalize="none"
					autocorrect="off"
					spellcheck="false"
					class="touch-target w-full rounded-xl border border-border bg-canvas px-3 text-sm text-ink focus:border-brand focus:bg-surface"
				/>
			</div>
			<div>
				<label for="edit-display-name" class="mb-1.5 block text-sm font-medium text-ink">
					Nombre visible
				</label>
				<input
					id="edit-display-name"
					type="text"
					bind:value={editDisplayName}
					required
					minlength="2"
					maxlength="120"
					class="touch-target w-full rounded-xl border border-border bg-canvas px-3 text-sm text-ink focus:border-brand focus:bg-surface"
				/>
			</div>
			<div>
				<label for="edit-role" class="mb-1.5 block text-sm font-medium text-ink">Rol</label>
				<select
					id="edit-role"
					bind:value={editRole}
					class="touch-target w-full rounded-xl border border-border bg-canvas px-3 text-sm text-ink"
				>
					<option value="facilitator">Facilitador</option>
					<option value="admin">Administrador</option>
				</select>
			</div>
			<label class="inline-flex items-center gap-2 text-sm text-ink">
				<input type="checkbox" bind:checked={editActive} class="h-4 w-4 accent-brand" />
				<span>Cuenta activa</span>
			</label>
			<div class="flex justify-end gap-2 pt-2">
				<button
					type="button"
					onclick={() => (editingUser = null)}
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

	<!-- Reset Password Modal -->
	<ModalDialog
		open={resetUser !== null}
		title="Restablecer contraseña"
		subtitle={resetUser ? `${resetUser.display_name} (@${resetUser.login})` : ''}
		size="sm"
		onclose={() => (resetUser = null)}
	>
		<form onsubmit={handleResetPassword} class="space-y-4">
			<div>
				<label for="reset-pass" class="mb-1.5 block text-sm font-medium text-ink">
					Nueva contraseña (mínimo 12 caracteres)
				</label>
				<div class="relative">
					<input
						id="reset-pass"
						type={showResetPass ? 'text' : 'password'}
						bind:value={resetPassword}
						required
						minlength="12"
						autocomplete="new-password"
						class="touch-target w-full rounded-xl border border-border bg-canvas pr-10 pl-3 text-sm text-ink focus:border-brand focus:bg-surface"
					/>
					<button
						type="button"
						onclick={() => (showResetPass = !showResetPass)}
						aria-pressed={showResetPass}
						aria-label={showResetPass ? 'Ocultar contraseña' : 'Mostrar contraseña'}
						class="absolute top-1/2 right-1.5 inline-flex h-8 w-8 -translate-y-1/2 items-center justify-center rounded-lg text-ink-muted hover:bg-surface-subtle"
					>
						{#if showResetPass}
							<EyeOff class="h-4 w-4" aria-hidden="true" />
						{:else}
							<Eye class="h-4 w-4" aria-hidden="true" />
						{/if}
					</button>
				</div>
			</div>
			<div class="flex justify-end gap-2 pt-2">
				<button
					type="button"
					onclick={() => (resetUser = null)}
					class="touch-target rounded-xl border border-border bg-canvas px-4 text-sm font-medium text-ink"
				>
					Cancelar
				</button>
				<button
					type="submit"
					disabled={busy}
					class="touch-target rounded-xl bg-brand px-5 text-sm font-semibold text-white hover:bg-brand-hover disabled:opacity-60"
				>
					{busy ? 'Actualizando…' : 'Actualizar clave'}
				</button>
			</div>
		</form>
	</ModalDialog>
{/if}
