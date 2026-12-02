import { useRef } from "react";
import type { TimeRange, Todo } from "../types/todo";
import { TodoItem } from "./TodoItem";

interface Props {
  todos: Todo[];
  now: number;
  onToggle: (id: string) => void;
  onStar: (id: string) => void;
  onDelete: (id: string) => void;
  onEditText: (id: string, text: string) => void;
  onSetTimeRange: (id: string, range: TimeRange) => void;
  onReorder: (dragId: string, targetId: string) => void;
}

export function TodoList({
  todos,
  now,
  onToggle,
  onStar,
  onDelete,
  onEditText,
  onSetTimeRange,
  onReorder,
}: Props) {
  const dragId = useRef<string | null>(null);

  return (
    <ul className="todo-list">
      {todos.length === 0 && (
        <li className="empty-hint">
          清单空空如也 ✨
          <br />
          在上方添加第一条待办吧
        </li>
      )}
      {todos.map((todo) => (
        <TodoItem
          key={todo.id}
          todo={todo}
          now={now}
          onToggle={onToggle}
          onStar={onStar}
          onDelete={onDelete}
          onEditText={onEditText}
          onSetTimeRange={onSetTimeRange}
          onDragStart={(e, id) => {
            dragId.current = id;
            e.dataTransfer.effectAllowed = "move";
          }}
          onDragOver={(e) => {
            e.preventDefault();
            e.dataTransfer.dropEffect = "move";
          }}
          onDrop={(e, id) => {
            e.preventDefault();
            if (dragId.current && dragId.current !== id) onReorder(dragId.current, id);
            dragId.current = null;
          }}
        />
      ))}
    </ul>
  );
}
