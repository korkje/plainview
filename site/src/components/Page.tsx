import { Box, Container, Flex, Link, Separator, Text, Theme } from "@radix-ui/themes";
import type { ReactNode } from "react";

export const REPO = "https://github.com/korkje/plainview";

export function Page({ children }: { children?: ReactNode }) {
  return (
    <Theme accentColor="indigo" grayColor="slate" radius="medium">
      <Flex direction="column" minHeight="100dvh">
        <Container size="3" px="4" flexGrow="0" asChild>
          <header>
            <Flex align="center" justify="between" py="4">
              <Link href="/" color="gray" highContrast underline="none" weight="bold" size="4">
                <Flex align="center" gap="2">
                  <svg className="mark" viewBox="0 3.5 16 8.5" width="32" height="17" aria-hidden="true">
                    <mask id="v" maskUnits="userSpaceOnUse" x="0" y="0" width="16" height="16">
                      <path d="M8.4 3L11.65 12L14.9 3" pathLength="1" fill="none" stroke="#fff" strokeWidth="5" />
                    </mask>
                    <path fill="currentColor" fillRule="evenodd" d="M0 12V4H2.4V4.8C4.4 2.9 7.7 4.3 7.7 7.5S4.4 12.1 2.5 10.4V12ZM2.45 7.5a1.4 1.5 0 1 0 2.8 0a1.4 1.5 0 1 0 -2.8 0" />
                    <path className="v" mask="url(#v)" d="M7.35 4H10.05L11.65 9.25L13.25 4H16L13 12H10.3Z" />
                  </svg>
                  plainview
                </Flex>
              </Link>
              <Flex gap="5" asChild>
                <nav aria-label="Main">
                  <Link href="/docs/getting-started/" color="gray" highContrast underline="hover">Docs</Link>
                  <Link href={REPO} color="gray" highContrast underline="hover">GitHub</Link>
                </nav>
              </Flex>
            </Flex>
          </header>
        </Container>
        <Box flexGrow="1" id="content">{children}</Box>
        <Container size="3" px="4" flexGrow="0" mt="9" asChild>
          <footer>
            <Separator size="4" />
            <Text as="p" size="2" color="gray" my="5">
              Open source under the MIT license. Early development.
            </Text>
          </footer>
        </Container>
      </Flex>
    </Theme>
  );
}
