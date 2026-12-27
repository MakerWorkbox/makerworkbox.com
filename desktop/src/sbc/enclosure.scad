module __Customizer_Limit__() {}
view = "workbox";
case_design = "shell";
// [side (front 0, rear 1, left 2, right 3), center along wall, above seam, width, height]
module lid() {
  for(p=openings) assert(p[1]-p[3]/2>=4 && p[1]+p[3]/2<=(p[0]<2?width:depth)-4 &&
    p[2]-p[4]/2>=1 && p[2]+p[4]/2<=top_height-3, "Check opening position after resizing");
  difference(){
    case_top(case_design);
    for(p=openings) translate([-gap-wallthick,-gap-wallthick,bottom_height+p[2]]) {
      if(p[0]<2) translate([p[1],p[0]==0?depth-wallthick/2:wallthick/2,0])
        cube([p[3],wallthick+1,p[4]],center=true);
      else translate([p[0]==2?wallthick/2:width-wallthick/2,p[1],0])
        cube([wallthick+1,p[3],p[4]],center=true);
    }
  }
}
if(output_part!="top") case_bottom(case_design);
if(output_part=="assembly") {
  translate([pcb_loc_x,pcb_loc_y,bottom_height-pcb_z+pcb_loc_z])
    sbc(sbc_model,cooling,fan_size,gpio_opening,uart_opening,false);
  translate([0,0,16]) lid();
} else if(output_part!="bottom")
  translate([0,output_part=="top"?depth:2*depth+20,case_z]) rotate([180,0,0]) lid();
