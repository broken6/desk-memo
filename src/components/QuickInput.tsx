import { useEffect, useRef, useState } from "react";

interface Props {
  onAdd: (text: string) => void;
}

export function QuickInput({ onAdd }: Props) {
  const [value, setValue] = useState("");
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    const focus = () => inputRef.current?.focus();
    window.addEventListener("memo-focus-input", focus);
    return () => window.removeEventListener("memo-focus-input", focus);
  }, []);

  function submit() {
    const text = value.trim();
    if (!text) return;
    onAdd(text);
    setValue("");
    inputRef.current?.focus();
  }

  return (
    <div className="quick-input">
      <span className="quick-input-plus">+</span>
      <input
        ref={inputRef}
        value={value}
        onChange={(e) => setValue(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter") submit();
        }}
        placeholder="添加一条待办，回车确认…"
        aria-label="快速添加待办"
        spellCheck={false}
      />
    </div>
  );
}
