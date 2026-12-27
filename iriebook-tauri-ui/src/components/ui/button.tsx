import * as React from "react"
import { cva, type VariantProps } from "class-variance-authority"

import { cn } from "../../lib/utils"

const buttonVariants = cva(
  "inline-flex cursor-pointer items-center justify-center gap-2 whitespace-nowrap rounded-md text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring disabled:pointer-events-none disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:size-4 [&_svg]:shrink-0",
  {
    variants: {
      variant: {
        default:
          "bg-primary text-primary-foreground shadow hover:bg-primary/90",
        destructive:
          "bg-destructive text-destructive-foreground shadow-sm hover:bg-destructive/90",
        outline:
          "border border-input bg-background shadow-sm hover:bg-accent hover:text-accent-foreground",
        secondary:
          "bg-secondary text-secondary-foreground shadow-sm hover:bg-secondary/80",
        ghost: "hover:bg-accent hover:text-accent-foreground",
        link: "text-primary underline-offset-4 hover:underline",
      },
      size: {
        default: "h-9 px-4 py-2",
        sm: "h-8 rounded-md px-3",
        lg: "h-10 rounded-md px-8",
        icon: "h-9 w-9",
      },
    },
    defaultVariants: {
      variant: "default",
      size: "default",
    },
  }
)

export interface ButtonProps
  extends React.ButtonHTMLAttributes<HTMLButtonElement>,
    VariantProps<typeof buttonVariants> {
  asChild?: boolean
}

function isTextOnly(children: React.ReactNode) {
  const nodes = React.Children.toArray(children)
  return nodes.length > 0 && nodes.every(node => typeof node === "string" || typeof node === "number")
}

/** Keep every button label optically centered beside its icon in WebKitGTK. */
function alignedButtonContent(children: React.ReactNode): React.ReactNode {
  return React.Children.map(children, child => {
    if (typeof child === "string") {
      return child.trim() ? <span className="translate-y-[2.5px]">{child}</span> : child
    }
    if (typeof child === "number") {
      return <span className="translate-y-[2.5px]">{child}</span>
    }
    if (!React.isValidElement(child)) return child
    if (child.type === React.Fragment) {
      const fragment = child as React.ReactElement<{ children?: React.ReactNode }>
      return React.cloneElement(fragment, undefined, alignedButtonContent(fragment.props.children))
    }
    if (child.type === "span") {
      const span = child as React.ReactElement<{ children?: React.ReactNode; className?: string }>
      if (isTextOnly(span.props.children)) {
        return React.cloneElement(span, { className: cn(span.props.className, "translate-y-[2.5px]") })
      }
    }
    return child
  })
}

const Button = React.forwardRef<HTMLButtonElement, ButtonProps>(
  ({ className, variant, size, children, ...props }, ref) => {
    return (
      <button
        className={cn(buttonVariants({ variant, size, className }))}
        ref={ref}
        {...props}
      >
        {alignedButtonContent(children)}
      </button>
    )
  }
)
Button.displayName = "Button"

export { Button, buttonVariants }
