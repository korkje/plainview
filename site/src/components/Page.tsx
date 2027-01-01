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
                  <svg className="mark" viewBox="0 1 16 14" width="26" height="22.75" aria-hidden="true">
                    <mask id="v" maskUnits="userSpaceOnUse" x="0" y="0" width="16" height="16">
                      <path d="M6.2 7.8L9.6 14.2L14.9 3" pathLength="1" fill="none" stroke="#fff" strokeWidth="4.2" />
                    </mask>
                    <path fill="currentColor" fillRule="evenodd" d="M.5 14V1.5H5A3.75 3.75 0 0 1 5 9H3.3V14ZM3.3 3.9V6.6H4.9A1.35 1.35 0 0 0 4.9 3.9Z" />
                    <path className="v" mask="url(#v)" d="M5.8 10Q7.3 9.8 8.3 8.8L9.7 11.5L12.8 4.5H15.8L11.1 14H8Z" />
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
        <Box flexGrow="1">{children}</Box>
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
