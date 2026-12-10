"use client";

import Image from "next/image";
import Link from "next/link";

interface League {
  name: string;
  wordmarkURL: string;
  shortcut: string;
}

interface LeagueMenuItemProps {
  league: League;
  countryInternalURL: string;
}

export default function LeagueMenuItem({ league, countryInternalURL }: LeagueMenuItemProps) {
  const href = `/${countryInternalURL}/${league.shortcut}`;

  return (
    <Link href={href}>
      <Image
        src={league.wordmarkURL}
        alt={league.name}
        width={100}
        height={40}
        className="object-contain"
      />
    </Link>
  );
}
