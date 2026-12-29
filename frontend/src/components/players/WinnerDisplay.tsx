// Shown once the storyteller records the outcome; replaces the player list.
export function WinnerDisplay({ winner }: { winner: string }) {
  return (
    <div
      className="flex flex-col items-center text-center mt-4 animate-in fade-in duration-1000"
      style={{
        fontFamily:
          "'Palatino Linotype', Palatino, 'Book Antiqua', Georgia, serif",
      }}
    >
      <div
        className={`text-[120px] leading-tight tracking-wide bg-gradient-to-b bg-clip-text text-transparent ${
          winner === "good"
            ? "from-[#7DB8FF] to-[#123A7A]"
            : "from-[#FF0000] to-[#690000]"
        }`}
      >
        {winner === "good" ? "Good wins" : "Evil wins"}
      </div>
    </div>
  );
}
