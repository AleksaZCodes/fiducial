// Two editor forms next to each other: the same entry in two languages. Each is
// the whole editor, so each saves on its own.
export default async function Compare({
  searchParams,
}: {
  searchParams: Promise<{ left?: string; right?: string }>;
}) {
  const { left, right } = await searchParams;
  // Only the editor's own pages are ever framed.
  const sides = [left, right].filter((p): p is string => Boolean(p?.startsWith("/keystatic/")));

  return (
    <main style={{ display: "flex", height: "100vh", margin: -8 }}>
      {sides.map((path) => (
        <iframe
          key={path}
          src={path}
          title={path}
          style={{ flex: 1, minWidth: 0, height: "100%", border: 0, borderRight: "1px solid #8884" }}
        />
      ))}
    </main>
  );
}
