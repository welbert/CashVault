import { useEffect, useRef } from "react";

// Pilha dos modais com Esc ativo: só o do topo (o último que ficou ativo) recebe o
// Esc. Assim um ConfirmModal aberto por cima de um modal de formulário fecha sozinho,
// sem o Esc vazar pro modal de trás (que fecharia ou reabriria a confirmação).
const stack: { current: () => void }[] = [];

function handleKeyDown(e: KeyboardEvent) {
  if (e.key !== "Escape") return;
  const top = stack[stack.length - 1];
  if (top) top.current();
}

export function useEscapeClose(active: boolean, onClose: () => void) {
  // ref pro handler mais recente: a posição na pilha só muda quando `active` muda,
  // não a cada render (o onClose dos modais costuma ser recriado a cada render).
  const handlerRef = useRef(onClose);
  handlerRef.current = onClose;

  useEffect(() => {
    if (!active) return;
    const entry = { current: () => handlerRef.current() };
    if (stack.length === 0) window.addEventListener("keydown", handleKeyDown);
    stack.push(entry);
    return () => {
      const i = stack.indexOf(entry);
      if (i >= 0) stack.splice(i, 1);
      if (stack.length === 0) window.removeEventListener("keydown", handleKeyDown);
    };
  }, [active]);
}
