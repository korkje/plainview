import { Box, Container, Flex, Link, Separator, Text, Theme } from "@radix-ui/themes";
import type { ReactNode } from "react";

export const REPO = "https://github.com/korkje/plainview";

export function Page({ children }: { children?: ReactNode }) {
  return (
    <Theme accentColor="indigo" grayColor="slate" radius="medium">
      <Flex direction="column" minHeight="100vh">
        <Container size="3" px="4" flexGrow="0" asChild>
          <header>
            <Flex align="center" justify="between" py="4">
              <Link href="/" color="gray" highContrast underline="none" weight="bold" size="4">
                <Flex align="center" gap="2">
                  <svg viewBox="0 0 16 16" width="22" height="22" fill="currentColor" aria-hidden="true">
                    <path fillRule="evenodd" d="M2 1H12.5Q14 1 14 2.5V9.5Q14 11 12.5 11H5.5V15H2ZM5.5 4.25H10.5V7.75H5.5Z" />
                  </svg>
                  Plainview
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
