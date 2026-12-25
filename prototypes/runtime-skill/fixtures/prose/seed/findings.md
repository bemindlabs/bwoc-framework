# Findings

## P1

SQL injection in the reporting API. It is exploited over the internet with no special conditions. The attacker needs an ordinary user account; nobody else has to do anything. Only the application itself is affected. The attacker can read the whole database and change a few non-critical fields. Availability is not affected.

## P2

Reflected XSS on the search page. Reachable over the internet, no special conditions, no account needed, but the victim must click a link. The flaw is in the web server while the damage happens in the victim's browser, a different security authority. The attacker can read some and alter some page data. No effect on availability.

## P3

Race condition in a setuid helper. The attacker needs a normal shell account on the machine and must win a hard-to-hit timing window. No other user is involved. The impact stays within the same operating system, where the attacker becomes root with total loss of confidentiality, integrity and availability.

## P4

A malformed discovery packet crashes the switch firmware for good until it is power cycled. It can only be sent from the same local network segment, needs no login, no user action and no special conditions. Only the switch is affected. Nothing can be read or changed.

