import { useEffect, useState } from "react";
import { commands, type BookInfo, type BookListView } from "../bindings";

export function useBookListView(books: BookInfo[]) {
  const [filter, setFilter] = useState("all");
  const [loaded, setLoaded] = useState<{ books: BookInfo[]; filter: string; view: BookListView } | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let cancelled = false;
    setError(null);
    commands.getBookListView(books, filter).then(result => {
      if (cancelled) return;
      if (result.status === "error") setError(result.error);
      else setLoaded({ books, filter, view: result.data });
    }).catch(error => { if (!cancelled) setError(String(error)); });
    return () => { cancelled = true; };
  }, [books, filter]);
  // Old row indices must never be used against a refreshed/sorted list.
  const view = loaded?.books === books && loaded.filter === filter ? loaded.view : null;
  return { filter, setFilter, view, languages: loaded?.view.languages ?? [], error };
}
