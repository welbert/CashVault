import { useEffect, useMemo, useState } from "react";
import { ConfirmModal } from "../components/ConfirmModal";
import { TagFormData, TagIcon, TagModal } from "../components/TagModal";
import { useToast } from "../context/ToastContext";
import { useActiveProfile } from "../hooks/useActiveProfile";
import { api, TagWithUsage } from "../lib/api";
import { logger } from "../logger";

const plural = (n: number) => `${n} movimentaç${n === 1 ? "ão" : "ões"}`;

export function TagsManager() {
  const { profile } = useActiveProfile();
  const toast = useToast();
  const [tags, setTags] = useState<TagWithUsage[]>([]);
  const [query, setQuery] = useState("");
  // undefined = janela fechada; null = nova tag; tag = editando
  const [modalTag, setModalTag] = useState<TagWithUsage | null | undefined>(undefined);
  const [deletingTag, setDeletingTag] = useState<TagWithUsage | null>(null);

  async function reload() {
    if (!profile) return;
    try {
      setTags(await api.tags.list(profile.id));
    } catch (err) {
      logger.error("falha ao listar tags", err);
    }
  }

  useEffect(() => {
    reload();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [profile]);

  const trimmedQuery = query.trim();
  const visible = useMemo(() => {
    const q = trimmedQuery.toLocaleLowerCase("pt-BR");
    return tags
      .filter((t) => t.name.toLocaleLowerCase("pt-BR").includes(q))
      .sort((a, b) => a.name.localeCompare(b.name, "pt-BR"));
  }, [tags, trimmedQuery]);

  async function handleSave(data: TagFormData) {
    if (!profile) return;
    if (modalTag) {
      await api.tags.update(modalTag.id, data);
    } else {
      await api.tags.create(profile.id, data.name, { icon: data.icon, color: data.color });
    }
    toast.show(modalTag ? `Tag "${data.name}" atualizada.` : `Tag "${data.name}" criada.`, "success");
    await reload();
  }

  async function confirmDelete() {
    if (!deletingTag) return;
    try {
      await api.tags.delete(deletingTag.id);
      await reload();
      toast.show(`Tag "${deletingTag.name}" excluída.`, "success");
    } catch (err) {
      logger.error("falha ao excluir tag", err);
      toast.show("Não foi possível excluir a tag.", "error");
    } finally {
      setDeletingTag(null);
    }
  }

  return (
    <div className="flex max-w-[1100px] flex-col gap-6">
      <header className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-bold text-theme-1">Tags</h1>
          <p className="mt-1 text-sm text-theme-3">Organize suas movimentações por categoria.</p>
        </div>
        <button
          onClick={() => setModalTag(null)}
          className="rounded-xl bg-gradient-to-br from-violet-700 to-violet-400 px-5 py-2.5 text-sm font-semibold text-theme-bg transition hover:brightness-110"
        >
          + Nova Tag
        </button>
      </header>

      <label className="flex h-12 items-center gap-3 rounded-xl border border-theme-border bg-theme-surface px-4 focus-within:border-violet-400">
        <span aria-hidden="true">🔍</span>
        <input
          type="search"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="Buscar tags..."
          aria-label="Buscar tags"
          className="h-full flex-1 bg-transparent text-sm text-theme-1 outline-none"
        />
      </label>

      <div className="grid grid-cols-[repeat(auto-fill,minmax(290px,1fr))] gap-3.5">
        {visible.map((tag) => (
          <div key={tag.id} className="flex items-center gap-3.5 rounded-2xl border border-theme-border bg-theme-surface p-4">
            <TagIcon icon={tag.icon} color={tag.color} />
            <div className="min-w-0 flex-1">
              <div className="truncate text-sm font-semibold text-theme-1" title={tag.name}>
                {tag.name}
              </div>
              <div className="text-xs text-theme-4">{plural(tag.usageCount)}</div>
            </div>
            <button
              onClick={() => setModalTag(tag)}
              aria-label={`Editar ${tag.name}`}
              title="Editar"
              className="grid h-[34px] w-[34px] shrink-0 place-items-center rounded-lg border border-theme-border bg-theme-raised text-theme-3 hover:border-violet-400 hover:text-theme-1"
            >
              ✎
            </button>
            <button
              onClick={() => setDeletingTag(tag)}
              aria-label={`Excluir ${tag.name}`}
              title="Excluir"
              className="grid h-[34px] w-[34px] shrink-0 place-items-center rounded-lg border border-theme-border bg-theme-raised text-theme-3 hover:border-rose-400/60 hover:text-rose-400"
            >
              🗑
            </button>
          </div>
        ))}

        {trimmedQuery && visible.length === 0 && (
          <div className="col-span-full py-10 text-center text-sm text-theme-4">Nenhuma tag encontrada para "{trimmedQuery}".</div>
        )}

        <button
          onClick={() => setModalTag(null)}
          className="flex min-h-[80px] flex-col items-center justify-center rounded-2xl border border-dashed border-theme-border p-4 text-center text-theme-4 hover:border-violet-400 hover:text-theme-1"
        >
          <strong className="text-sm text-violet-300">+ Nova Tag</strong>
          <small className="text-xs">Crie uma nova tag para organizar suas movimentações.</small>
        </button>
      </div>

      <TagModal open={modalTag !== undefined} editing={modalTag ?? null} existing={tags} onClose={() => setModalTag(undefined)} onSubmit={handleSave} />

      <ConfirmModal
        open={!!deletingTag}
        title="Excluir tag"
        message={
          deletingTag && deletingTag.usageCount > 0
            ? `A tag "${deletingTag.name}" está aplicada em ${plural(deletingTag.usageCount)}. Se excluir, ela${
                deletingTag.usageCount === 1 ? "" : "s"
              } ficará${deletingTag.usageCount === 1 ? "" : "ão"} sem essa tag. Continuar?`
            : `Excluir a tag "${deletingTag?.name}"?`
        }
        confirmLabel="Excluir"
        danger
        onConfirm={confirmDelete}
        onCancel={() => setDeletingTag(null)}
      />
    </div>
  );
}
