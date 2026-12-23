import { RefObject, useEffect, useRef } from "react";

/**
 * Chama `onOutside` num mousedown fora de `ref` enquanto `active` (popovers). `anchorRef`
 * (opcional) também conta como "dentro" — o botão que abre/fecha o popover, pra que o
 * mousedown nele não feche o popover antes do click alternar. Assim o botão não precisa
 * parar a propagação, e o mousedown nele ainda fecha os OUTROS popovers abertos.
 */
export function useClickOutside(
  ref: RefObject<HTMLElement | null>,
  active: boolean,
  onOutside: () => void,
  anchorRef?: RefObject<HTMLElement | null>,
) {
  const handlerRef = useRef(onOutside);
  handlerRef.current = onOutside;

  useEffect(() => {
    if (!active) return;
    function onMouseDown(e: MouseEvent) {
      const target = e.target as Node;
      if (anchorRef?.current?.contains(target)) return;
      if (ref.current && !ref.current.contains(target)) handlerRef.current();
    }
    document.addEventListener("mousedown", onMouseDown);
    return () => document.removeEventListener("mousedown", onMouseDown);
  }, [active, ref, anchorRef]);
}
